use serde::{Deserialize,Serialize};
use rand::{RngCore,rngs::OsRng};
use sha2::Sha256;
use std::{fs,path::Path};
use zeroize::Zeroizing;
#[derive(Serialize,Deserialize)]
struct Lock { salt:[u8;32], hash:[u8;32], locked:bool, #[serde(default)] failed:u32, #[serde(default)] next_try:u64 }
const ROUNDS:u32=600_000;
fn read(path:&Path)->Result<Option<Lock>,String>{match fs::read(path){Ok(b)=>serde_json::from_slice(&b).map(Some).map_err(|_|"Файл блокировки повреждён".into()),Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(None),Err(e)=>Err(e.to_string())}}
fn write(path:&Path,l:&Lock)->Result<(),String>{let temp=path.with_extension(format!("{}.tmp",std::process::id()));let bytes=serde_json::to_vec(l).map_err(|e|e.to_string())?;fs::write(&temp,bytes).and_then(|_|fs::rename(&temp,path)).map_err(|e|e.to_string())}
fn hash(p:&str,s:&[u8;32])->Zeroizing<[u8;32]>{let mut out=Zeroizing::new([0u8;32]);pbkdf2::pbkdf2_hmac::<Sha256>(p.as_bytes(),s,ROUNDS,&mut *out);out}
fn verify(l:&Lock,p:&str)->bool{use subtle::ConstantTimeEq;bool::from(l.hash.as_slice().ct_eq(hash(p,&l.salt).as_slice()))}
pub fn state(path:&Path)->(bool,bool){match read(path){Ok(Some(l))=>(true,l.locked),Ok(None)=>(false,false),Err(_)=>(true,true)}}
pub fn setup(path:&Path,old:&str,new:&str)->Result<(),String>{let l=read(path)?;if let Some(l)=l{if l.locked||!verify(&l,old){return Err("Неверный текущий пароль".into())}}if new.chars().count()<4||new.len()>256{return Err("Пароль: от 4 символов, до 256 байт".into())}let mut salt=[0u8;32];OsRng.try_fill_bytes(&mut salt).map_err(|e|e.to_string())?;let hash=*hash(new,&salt);write(path,&Lock{salt,hash,locked:false,failed:0,next_try:0})}
pub fn disable(path:&Path,p:&str)->Result<(),String>{let l=read(path)?.ok_or("Блокировка не настроена")?;if l.locked||!verify(&l,p){return Err("Неверный пароль".into())}fs::remove_file(path).map_err(|e|e.to_string())}
pub fn lock(path:&Path)->Result<(),String>{let mut l=read(path)?.ok_or("Сначала установи пароль в настройках")?;l.locked=true;write(path,&l)}
pub fn unlock(path:&Path,p:&str)->Result<(),String>{let mut l=read(path)?.ok_or("Блокировка не настроена")?;let now=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();if now<l.next_try{return Err(format!("Повтори через {} с",l.next_try-now))}if !verify(&l,p){l.failed=l.failed.saturating_add(1);if l.failed>=3{l.next_try=now+5u64.saturating_mul(1u64<<l.failed.saturating_sub(3).min(6));}write(path,&l)?;return Err(if l.next_try>now{format!("Неверный пароль. Повтори через {} с",l.next_try-now)}else{"Неверный пароль".into()})}l.locked=false;l.failed=0;l.next_try=0;write(path,&l)}
