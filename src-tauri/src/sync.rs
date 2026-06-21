use crate::db::{now, Database};
use crate::error::{AppError, AppResult};
use crate::models::{SyncConfig, SyncSetupInput};
use async_trait::async_trait;
use aws_config::BehaviorVersion;
use aws_credential_types::Credentials;
use aws_sdk_s3::{config::Region, primitives::ByteStream, Client as S3Client};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use chacha20poly1305::{aead::{Aead, KeyInit, Payload}, Key, XChaCha20Poly1305, XNonce};
use rand::{rngs::OsRng, RngCore};
use regex::Regex;
use reqwest::{Client, Method, StatusCode};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

const SERVICE: &str = "com.dainguyen.briefly";
const MASTER_KEY_ACCOUNT: &str = "sync_master_key";
const ENVELOPE_OBJECT: &str = "key-envelope.json";

#[derive(Clone)]
pub struct SyncService {
    db: Arc<Database>,
    http: Client,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all="camelCase")]
struct KeyEnvelope { version:u8, salt:String, nonce:String, wrapped_key:String }

#[derive(Serialize, Deserialize)]
struct EncryptedBlob { version:u8, nonce:String, ciphertext:String }

impl SyncService {
    pub fn new(db: Arc<Database>) -> AppResult<Self> {
        Ok(Self { db,http:Client::builder().connect_timeout(std::time::Duration::from_secs(10)).timeout(std::time::Duration::from_secs(120)).build()? })
    }

    pub async fn configure(&self, input: SyncSetupInput) -> AppResult<String> {
        if !matches!(input.backend.as_str(),"webdav"|"s3") { return Err(AppError::InvalidInput("sync backend must be webdav or s3".into())); }
        if input.passphrase.chars().count()<12 { return Err(AppError::InvalidInput("sync passphrase must contain at least 12 characters".into())); }
        if !input.endpoint.starts_with("https://") && !input.endpoint.starts_with("http://127.0.0.1:") && !input.endpoint.starts_with("http://localhost:") {
            return Err(AppError::InvalidInput("sync endpoint must use HTTPS".into()));
        }
        let config=SyncConfig { backend:input.backend.clone(),endpoint:input.endpoint.trim_end_matches('/').to_owned(),bucket:input.bucket.clone(),prefix:input.prefix.clone(),username:input.username.clone(),region:input.region.clone() };
        self.db.set_setting("sync_config",&serde_json::to_string(&config)?,false)?;
        match input.backend.as_str() {
            "webdav" => { set_secret("webdav_password",input.password.as_deref().unwrap_or_default())?; }
            "s3" => { set_secret("s3_access_key",input.access_key.as_deref().unwrap_or_default())?;set_secret("s3_secret_key",input.secret_key.as_deref().unwrap_or_default())?; }
            _=>unreachable!(),
        }
        let store=ObjectStore::from_config(&config,&self.http).await?;
        let master=if let Some(bytes)=store.get(ENVELOPE_OBJECT).await? { unwrap_master_key(&bytes,&input.passphrase)? } else { let key=random_bytes::<32>(); let envelope=wrap_master_key(&key,&input.passphrase)?;store.put(ENVELOPE_OBJECT,serde_json::to_vec(&envelope)?).await?;key };
        set_secret(MASTER_KEY_ACCOUNT,&BASE64.encode(master))?;
        Ok(format!("Đã cấu hình {} và lưu recovery key: {}",input.backend,BASE64.encode(master)))
    }

    pub async fn sync_now(&self) -> AppResult<String> {
        let Some(config_json)=self.db.get_setting("sync_config")? else { return Ok("Chưa cấu hình cloud sync. App vẫn hoạt động hoàn toàn cục bộ.".into()); };
        let config:SyncConfig=serde_json::from_str(&config_json)?;
        let master=load_master_key()?;
        let store=ObjectStore::from_config(&config,&self.http).await?;
        let snapshot=self.db.sync_snapshot()?;
        let blob=encrypt_blob(&master,&serde_json::to_vec(&snapshot)?,b"briefly-snapshot-v1")?;
        let object=format!("devices/{}.json.enc",self.db.device_id());
        store.put(&object,serde_json::to_vec(&blob)?).await?;
        let mut merged=0;
        for key in store.list("devices/").await? {
            if key==object || !key.ends_with(".json.enc") { continue; }
            if let Some(remote)=store.get(&key).await? {
                let blob:EncryptedBlob=serde_json::from_slice(&remote)?;
                let plain=decrypt_blob(&master,&blob,b"briefly-snapshot-v1")?;
                let value:serde_json::Value=serde_json::from_slice(&plain)?;
                merged+=self.db.merge_sync_snapshot(&value)?;
            }
        }
        self.db.set_setting("last_sync_at",&now(),false)?;
        Ok(format!("Đồng bộ hoàn tất; đã áp dụng {merged} thay đổi từ thiết bị khác."))
    }
}

enum ObjectStore {
    WebDav { client:Client,base:String,username:Option<String>,password:String },
    S3 { client:S3Client,bucket:String,prefix:String },
}

impl ObjectStore {
    async fn from_config(config:&SyncConfig,http:&Client)->AppResult<Self>{
        match config.backend.as_str(){
            "webdav"=>Ok(Self::WebDav{client:http.clone(),base:join_path(&config.endpoint,config.prefix.as_deref().unwrap_or("briefly")),username:config.username.clone(),password:get_secret("webdav_password").unwrap_or_default()}),
            "s3"=>{
                let access=get_secret("s3_access_key")?;let secret=get_secret("s3_secret_key")?;
                let credentials=Credentials::new(access,secret,None,None,"briefly");
                let sdk=aws_config::defaults(BehaviorVersion::latest()).region(Region::new(config.region.clone().unwrap_or_else(||"us-east-1".into()))).credentials_provider(credentials).endpoint_url(&config.endpoint).load().await;
                let s3_config=aws_sdk_s3::config::Builder::from(&sdk).force_path_style(true).build();
                Ok(Self::S3{client:S3Client::from_conf(s3_config),bucket:config.bucket.clone().ok_or_else(||AppError::InvalidInput("S3 bucket is required".into()))?,prefix:config.prefix.clone().unwrap_or_else(||"briefly".into())})
            }
            _=>Err(AppError::InvalidInput("unknown sync backend".into())),
        }
    }
}

#[async_trait]
trait StoreOps {
    async fn put(&self,key:&str,bytes:Vec<u8>)->AppResult<()>;
    async fn get(&self,key:&str)->AppResult<Option<Vec<u8>>>;
    async fn list(&self,prefix:&str)->AppResult<Vec<String>>;
}

#[async_trait]
impl StoreOps for ObjectStore {
    async fn put(&self,key:&str,bytes:Vec<u8>)->AppResult<()> { match self {
        Self::WebDav{client,base,username,password}=>{let mut req=client.put(join_path(base,key));if let Some(user)=username{req=req.basic_auth(user,Some(password));}let response=req.body(bytes).send().await?;if !response.status().is_success(){return Err(AppError::Sync(format!("WebDAV PUT returned {}",response.status())));}Ok(())},
        Self::S3{client,bucket,prefix}=>{client.put_object().bucket(bucket).key(join_key(prefix,key)).body(ByteStream::from(bytes)).send().await.map_err(|error|AppError::Sync(error.to_string()))?;Ok(())}
    }}
    async fn get(&self,key:&str)->AppResult<Option<Vec<u8>>> { match self {
        Self::WebDav{client,base,username,password}=>{let mut req=client.get(join_path(base,key));if let Some(user)=username{req=req.basic_auth(user,Some(password));}let response=req.send().await?;if response.status()==StatusCode::NOT_FOUND{return Ok(None);}if !response.status().is_success(){return Err(AppError::Sync(format!("WebDAV GET returned {}",response.status())));}Ok(Some(response.bytes().await?.to_vec()))},
        Self::S3{client,bucket,prefix}=>match client.get_object().bucket(bucket).key(join_key(prefix,key)).send().await {Ok(response)=>Ok(Some(response.body.collect().await.map_err(|error|AppError::Sync(error.to_string()))?.into_bytes().to_vec())),Err(error)=>{let message=error.to_string();if message.contains("NoSuchKey")||message.contains("404"){Ok(None)}else{Err(AppError::Sync(message))}}}
    }}
    async fn list(&self,prefix:&str)->AppResult<Vec<String>> { match self {
        Self::WebDav{client,base,username,password}=>{let method=Method::from_bytes(b"PROPFIND").map_err(|error|AppError::Sync(error.to_string()))?;let mut req=client.request(method,join_path(base,prefix)).header("Depth","1");if let Some(user)=username{req=req.basic_auth(user,Some(password));}let response=req.send().await?;if !response.status().is_success(){return Err(AppError::Sync(format!("WebDAV PROPFIND returned {}",response.status())));}let body=response.text().await?;let regex=Regex::new(r"(?i)<[^>]*href[^>]*>([^<]+)</[^>]*href>").map_err(|error|AppError::Sync(error.to_string()))?;Ok(regex.captures_iter(&body).filter_map(|capture|capture.get(1)).filter_map(|value|value.as_str().split('/').filter(|part|!part.is_empty()).next_back()).filter(|name|name.ends_with(".json.enc")).map(|name|format!("devices/{name}")).collect())},
        Self::S3{client,bucket,prefix:root}=>{let full_prefix=join_key(root,prefix);let response=client.list_objects_v2().bucket(bucket).prefix(&full_prefix).send().await.map_err(|error|AppError::Sync(error.to_string()))?;Ok(response.contents().iter().filter_map(|item|item.key()).map(|key|key.strip_prefix(&format!("{}/",root.trim_matches('/'))).unwrap_or(key).to_owned()).collect())}
    }}
}

fn wrap_master_key(master:&[u8;32],passphrase:&str)->AppResult<KeyEnvelope>{let salt=random_bytes::<16>();let mut wrapping=[0u8;32];argon2::Argon2::default().hash_password_into(passphrase.as_bytes(),&salt,&mut wrapping).map_err(|error|AppError::Sync(error.to_string()))?;let nonce=random_bytes::<24>();let cipher=XChaCha20Poly1305::new(Key::from_slice(&wrapping));let wrapped=cipher.encrypt(XNonce::from_slice(&nonce),Payload{msg:master,aad:b"briefly-key-envelope-v1"}).map_err(|_|AppError::Sync("could not wrap sync key".into()))?;Ok(KeyEnvelope{version:1,salt:BASE64.encode(salt),nonce:BASE64.encode(nonce),wrapped_key:BASE64.encode(wrapped)})}
fn unwrap_master_key(bytes:&[u8],passphrase:&str)->AppResult<[u8;32]>{let envelope:KeyEnvelope=serde_json::from_slice(bytes)?;let salt=BASE64.decode(envelope.salt).map_err(|error|AppError::Sync(error.to_string()))?;let nonce=BASE64.decode(envelope.nonce).map_err(|error|AppError::Sync(error.to_string()))?;let wrapped=BASE64.decode(envelope.wrapped_key).map_err(|error|AppError::Sync(error.to_string()))?;let mut wrapping=[0u8;32];argon2::Argon2::default().hash_password_into(passphrase.as_bytes(),&salt,&mut wrapping).map_err(|error|AppError::Sync(error.to_string()))?;let plain=XChaCha20Poly1305::new(Key::from_slice(&wrapping)).decrypt(XNonce::from_slice(&nonce),Payload{msg:&wrapped,aad:b"briefly-key-envelope-v1"}).map_err(|_|AppError::Sync("wrong passphrase or damaged key envelope".into()))?;plain.try_into().map_err(|_|AppError::Sync("invalid master key length".into()))}
fn encrypt_blob(master:&[u8;32],plain:&[u8],aad:&[u8])->AppResult<EncryptedBlob>{let nonce=random_bytes::<24>();let ciphertext=XChaCha20Poly1305::new(Key::from_slice(master)).encrypt(XNonce::from_slice(&nonce),Payload{msg:plain,aad}).map_err(|_|AppError::Sync("encryption failed".into()))?;Ok(EncryptedBlob{version:1,nonce:BASE64.encode(nonce),ciphertext:BASE64.encode(ciphertext)})}
fn decrypt_blob(master:&[u8;32],blob:&EncryptedBlob,aad:&[u8])->AppResult<Vec<u8>>{let nonce=BASE64.decode(&blob.nonce).map_err(|error|AppError::Sync(error.to_string()))?;let ciphertext=BASE64.decode(&blob.ciphertext).map_err(|error|AppError::Sync(error.to_string()))?;XChaCha20Poly1305::new(Key::from_slice(master)).decrypt(XNonce::from_slice(&nonce),Payload{msg:&ciphertext,aad}).map_err(|_|AppError::Sync("snapshot authentication failed".into()))}
fn load_master_key()->AppResult<[u8;32]>{let value=BASE64.decode(get_secret(MASTER_KEY_ACCOUNT)?).map_err(|error|AppError::Sync(error.to_string()))?;value.try_into().map_err(|_|AppError::Sync("invalid master key in keychain".into()))}
fn random_bytes<const N:usize>()->[u8;N]{let mut bytes=[0u8;N];OsRng.fill_bytes(&mut bytes);bytes}
fn join_path(base:&str,path:&str)->String{format!("{}/{}",base.trim_end_matches('/'),path.trim_matches('/'))}
fn join_key(prefix:&str,key:&str)->String{format!("{}/{}",prefix.trim_matches('/'),key.trim_matches('/'))}
fn set_secret(account:&str,value:&str)->AppResult<()>{keyring::Entry::new(SERVICE,account).map_err(|error|AppError::Keyring(error.to_string()))?.set_password(value).map_err(|error|AppError::Keyring(error.to_string()))}
fn get_secret(account:&str)->AppResult<String>{keyring::Entry::new(SERVICE,account).map_err(|error|AppError::Keyring(error.to_string()))?.get_password().map_err(|error|AppError::Keyring(error.to_string()))}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn envelope_and_snapshot_round_trip(){let master=random_bytes::<32>();let envelope=wrap_master_key(&master,"correct horse battery staple").unwrap();let restored=unwrap_master_key(&serde_json::to_vec(&envelope).unwrap(),"correct horse battery staple").unwrap();assert_eq!(master,restored);let blob=encrypt_blob(&master,b"private news",b"test").unwrap();assert_eq!(decrypt_blob(&master,&blob,b"test").unwrap(),b"private news");assert!(decrypt_blob(&master,&blob,b"wrong").is_err());}
}

