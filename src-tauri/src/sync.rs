use crate::db::{now, Database};
use crate::error::{AppError, AppResult};
use crate::models::{SyncConfig, SyncSetupInput};
use async_trait::async_trait;
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use chacha20poly1305::{aead::{Aead, KeyInit, Payload}, Key, XChaCha20Poly1305, XNonce};
use rand::{rngs::OsRng, RngCore};
use regex::Regex;
use reqwest::{Client, Method, Response, StatusCode};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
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
    S3 { client:Client,endpoint:String,bucket:String,prefix:String,region:String,access_key:String,secret_key:String },
}

impl ObjectStore {
    async fn from_config(config:&SyncConfig,http:&Client)->AppResult<Self>{
        match config.backend.as_str(){
            "webdav"=>Ok(Self::WebDav{client:http.clone(),base:join_path(&config.endpoint,config.prefix.as_deref().unwrap_or("briefly")),username:config.username.clone(),password:get_secret("webdav_password").unwrap_or_default()}),
            "s3"=>{
                let access=get_secret("s3_access_key")?;let secret=get_secret("s3_secret_key")?;
                Ok(Self::S3{client:http.clone(),endpoint:config.endpoint.clone(),bucket:config.bucket.clone().ok_or_else(||AppError::InvalidInput("S3 bucket is required".into()))?,prefix:config.prefix.clone().unwrap_or_else(||"briefly".into()),region:config.region.clone().unwrap_or_else(||"us-east-1".into()),access_key:access,secret_key:secret})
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
        Self::S3{client,endpoint,bucket,prefix,region,access_key,secret_key}=>{let response=s3_request(client,endpoint,bucket,&join_key(prefix,key),region,access_key,secret_key,Method::PUT,None,bytes).await?;if !response.status().is_success(){return Err(AppError::Sync(format!("S3 PUT returned {}",response.status())));}Ok(())}
    }}
    async fn get(&self,key:&str)->AppResult<Option<Vec<u8>>> { match self {
        Self::WebDav{client,base,username,password}=>{let mut req=client.get(join_path(base,key));if let Some(user)=username{req=req.basic_auth(user,Some(password));}let response=req.send().await?;if response.status()==StatusCode::NOT_FOUND{return Ok(None);}if !response.status().is_success(){return Err(AppError::Sync(format!("WebDAV GET returned {}",response.status())));}Ok(Some(response.bytes().await?.to_vec()))},
        Self::S3{client,endpoint,bucket,prefix,region,access_key,secret_key}=>{let response=s3_request(client,endpoint,bucket,&join_key(prefix,key),region,access_key,secret_key,Method::GET,None,Vec::new()).await?;if response.status()==StatusCode::NOT_FOUND{return Ok(None);}if !response.status().is_success(){return Err(AppError::Sync(format!("S3 GET returned {}",response.status())));}Ok(Some(response.bytes().await?.to_vec()))}
    }}
    async fn list(&self,prefix:&str)->AppResult<Vec<String>> { match self {
        Self::WebDav{client,base,username,password}=>{let method=Method::from_bytes(b"PROPFIND").map_err(|error|AppError::Sync(error.to_string()))?;let mut req=client.request(method,join_path(base,prefix)).header("Depth","1");if let Some(user)=username{req=req.basic_auth(user,Some(password));}let response=req.send().await?;if !response.status().is_success(){return Err(AppError::Sync(format!("WebDAV PROPFIND returned {}",response.status())));}let body=response.text().await?;let regex=Regex::new(r"(?i)<[^>]*href[^>]*>([^<]+)</[^>]*href>").map_err(|error|AppError::Sync(error.to_string()))?;Ok(regex.captures_iter(&body).filter_map(|capture|capture.get(1)).filter_map(|value|value.as_str().split('/').filter(|part|!part.is_empty()).next_back()).filter(|name|name.ends_with(".json.enc")).map(|name|format!("devices/{name}")).collect())},
        Self::S3{client,endpoint,bucket,prefix:root,region,access_key,secret_key}=>{let full_prefix=join_key(root,prefix);let query=format!("list-type=2&prefix={}",aws_uri_encode(&full_prefix,true));let response=s3_request(client,endpoint,bucket,"",region,access_key,secret_key,Method::GET,Some(&query),Vec::new()).await?;if !response.status().is_success(){return Err(AppError::Sync(format!("S3 LIST returned {}",response.status())));}let body=response.text().await?;let regex=Regex::new(r"(?s)<Key>(.*?)</Key>").map_err(|error|AppError::Sync(error.to_string()))?;Ok(regex.captures_iter(&body).filter_map(|capture|capture.get(1)).map(|value|value.as_str()).map(|key|key.strip_prefix(&format!("{}/",root.trim_matches('/'))).unwrap_or(key).to_owned()).collect())}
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
async fn s3_request(client:&Client,endpoint:&str,bucket:&str,key:&str,region:&str,access_key:&str,secret_key:&str,method:Method,query:Option<&str>,body:Vec<u8>)->AppResult<Response>{
    use hmac::{Hmac,Mac};
    let encoded_key=key.split('/').filter(|part|!part.is_empty()).map(|part|aws_uri_encode(part,false)).collect::<Vec<_>>().join("/");
    let mut url=url::Url::parse(&format!("{}/{}/{}",endpoint.trim_end_matches('/'),aws_uri_encode(bucket,false),encoded_key)).map_err(|error|AppError::Sync(error.to_string()))?;
    if let Some(query)=query{url.set_query(Some(query));}
    let host=match url.port(){Some(port)=>format!("{}:{port}",url.host_str().unwrap_or_default()),None=>url.host_str().unwrap_or_default().to_owned()};
    let timestamp=chrono::Utc::now();let amz_date=timestamp.format("%Y%m%dT%H%M%SZ").to_string();let date=timestamp.format("%Y%m%d").to_string();
    let payload_hash=hex::encode(Sha256::digest(&body));let canonical_query=url.query().unwrap_or_default();let canonical_headers=format!("host:{host}\nx-amz-content-sha256:{payload_hash}\nx-amz-date:{amz_date}\n");let signed_headers="host;x-amz-content-sha256;x-amz-date";
    let canonical_request=format!("{}\n{}\n{}\n{}\n{}\n{}",method.as_str(),url.path(),canonical_query,canonical_headers,signed_headers,payload_hash);
    let scope=format!("{date}/{region}/s3/aws4_request");let string_to_sign=format!("AWS4-HMAC-SHA256\n{amz_date}\n{scope}\n{}",hex::encode(Sha256::digest(canonical_request.as_bytes())));
    fn sign(key:&[u8],data:&str)->Vec<u8>{let mut mac=<Hmac::<Sha256> as hmac::Mac>::new_from_slice(key).expect("HMAC accepts any key length");mac.update(data.as_bytes());mac.finalize().into_bytes().to_vec()}
    let date_key=sign(format!("AWS4{secret_key}").as_bytes(),&date);let region_key=sign(&date_key,region);let service_key=sign(&region_key,"s3");let signing_key=sign(&service_key,"aws4_request");let signature=hex::encode(sign(&signing_key,&string_to_sign));
    let authorization=format!("AWS4-HMAC-SHA256 Credential={access_key}/{scope}, SignedHeaders={signed_headers}, Signature={signature}");
    client.request(method,url).header("host",host).header("x-amz-date",amz_date).header("x-amz-content-sha256",payload_hash).header("authorization",authorization).body(body).send().await.map_err(AppError::from)
}
fn aws_uri_encode(value:&str,keep_slash:bool)->String{value.bytes().map(|byte|match byte{b'A'..=b'Z'|b'a'..=b'z'|b'0'..=b'9'|b'-'|b'_'|b'.'|b'~'=>char::from(byte).to_string(),b'/' if keep_slash=>"/".into(),_=>format!("%{byte:02X}")}).collect()}
fn set_secret(account:&str,value:&str)->AppResult<()>{keyring::Entry::new(SERVICE,account).map_err(|error|AppError::Keyring(error.to_string()))?.set_password(value).map_err(|error|AppError::Keyring(error.to_string()))}
fn get_secret(account:&str)->AppResult<String>{keyring::Entry::new(SERVICE,account).map_err(|error|AppError::Keyring(error.to_string()))?.get_password().map_err(|error|AppError::Keyring(error.to_string()))}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn envelope_and_snapshot_round_trip(){let master=random_bytes::<32>();let envelope=wrap_master_key(&master,"correct horse battery staple").unwrap();let restored=unwrap_master_key(&serde_json::to_vec(&envelope).unwrap(),"correct horse battery staple").unwrap();assert_eq!(master,restored);let blob=encrypt_blob(&master,b"private news",b"test").unwrap();assert_eq!(decrypt_blob(&master,&blob,b"test").unwrap(),b"private news");assert!(decrypt_blob(&master,&blob,b"wrong").is_err());}
}
