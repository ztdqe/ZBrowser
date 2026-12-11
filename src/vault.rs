//! Explicit CSV import into a Z Browser vault encrypted with Windows user DPAPI.
//! No Opera password DB access, no network, no plaintext file output.
use serde::{Deserialize,Serialize};
use std::{ffi::c_void,fs,path::Path,ptr};
use url::Url;
use zeroize::{Zeroize,Zeroizing};

#[derive(Serialize,Deserialize)]
pub struct Login {pub origin:String,pub username:String,pub password:String}
impl Drop for Login {fn drop(&mut self){self.password.zeroize();self.username.zeroize();}}
#[derive(Serialize)]
pub struct LoginInfo {pub id:u64,pub username:String}
#[repr(C)]struct Blob{len:u32,data:*mut u8}
#[link(name="Crypt32")]
extern "system"{
    fn CryptProtectData(input:*const Blob,description:*const u16,entropy:*const Blob,reserved:*mut c_void,prompt:*mut c_void,flags:u32,output:*mut Blob)->i32;
    fn CryptUnprotectData(input:*const Blob,description:*mut *mut u16,entropy:*const Blob,reserved:*mut c_void,prompt:*mut c_void,flags:u32,output:*mut Blob)->i32;
}
#[link(name="Kernel32")]
extern "system"{fn LocalFree(h:*mut c_void)->*mut c_void;}
fn dpapi(data:&[u8],encrypt:bool)->Result<Vec<u8>,String>{
    let input=Blob{len:u32::try_from(data.len()).map_err(|_|"Слишком много данных")?,data:data.as_ptr() as *mut u8};
    let mut out=Blob{len:0,data:ptr::null_mut()};
    unsafe{
        let ok=if encrypt{CryptProtectData(&input,ptr::null(),ptr::null(),ptr::null_mut(),ptr::null_mut(),1,&mut out)}else{CryptUnprotectData(&input,ptr::null_mut(),ptr::null(),ptr::null_mut(),ptr::null_mut(),1,&mut out)};
        if ok==0{return Err(format!("Ошибка Windows DPAPI: {}",std::io::Error::last_os_error()))}
        if out.data.is_null(){return Err("Windows DPAPI вернул пустой результат".into())}
        let bytes=std::slice::from_raw_parts_mut(out.data,out.len as usize);
        let result=bytes.to_vec();if !encrypt{bytes.zeroize();}let _=LocalFree(out.data.cast());Ok(result)
    }
}
pub fn origin(url:&str)->Option<String>{
    let u=Url::parse(url).ok()?;if !matches!(u.scheme(),"http"|"https")||u.host_str().is_none()||!u.username().is_empty()||u.password().is_some(){return None}Some(u.origin().ascii_serialization())
}
fn load(path:&Path)->Result<Vec<Login>,String>{
    let data=match fs::read(path){Ok(b)=>b,Err(e) if e.kind()==std::io::ErrorKind::NotFound=>return Ok(Vec::new()),Err(e)=>return Err(e.to_string())};
    if data.len()>64*1024*1024{return Err("Хранилище слишком большое".into())}
    let plain=Zeroizing::new(dpapi(&data,false)?);
    serde_json::from_slice(&plain).map_err(|_|"Не удалось прочитать хранилище паролей".into())
}
fn save(path:&Path,entries:&[Login])->Result<(),String>{
    let plain=Zeroizing::new(serde_json::to_vec(entries).map_err(|_|"Ошибка записи паролей")?);
    let data=dpapi(&plain,true)?;let tmp=path.with_extension("tmp");
    fs::write(&tmp,data).map_err(|e|e.to_string())?;fs::rename(tmp,path).map_err(|e|e.to_string())
}
pub fn import_csv(path:&Path,source:&Path)->Result<(usize,usize,usize),String>{
    if fs::metadata(source).map_err(|e|e.to_string())?.len()>32*1024*1024{return Err("CSV слишком большой".into())}
    let mut entries=load(path)?;
    let mut reader=csv::ReaderBuilder::new().from_path(source).map_err(|_|"Не удалось открыть CSV")?;
    let header=reader.headers().map_err(|_|"Не удалось прочитать заголовок CSV")?.clone();
    let col=|names:&[&str]|header.iter().position(|v|names.iter().any(|n|v.trim_start_matches('\u{feff}').trim().eq_ignore_ascii_case(n)));
    let u=col(&["url","website","origin"]).ok_or("В CSV нет поля url")?;
    let n=col(&["username","login"]).ok_or("В CSV нет поля username")?;
    let p=col(&["password"]).ok_or("В CSV нет поля password")?;
    let(mut added,mut updated,mut skipped)=(0,0,0);
    for row in reader.records(){let row=row.map_err(|_|"Некорректная строка CSV; импорт отменён")?;
        let (Some(site),Some(name),Some(password))=(row.get(u).and_then(origin),row.get(n),row.get(p))else{skipped+=1;continue};
        if password.is_empty()||password.len()>65536||name.len()>4096{skipped+=1;continue}
        if let Some(old)=entries.iter_mut().find(|e|e.origin==site&&e.username==name){old.password.zeroize();old.password=password.to_owned();updated+=1;}else{entries.push(Login{origin:site,username:name.to_owned(),password:password.to_owned()});added+=1;}
    }
    if added+updated>0{save(path,&entries)?;}Ok((added,updated,skipped))
}
pub fn info(path:&Path,url:&str)->Result<(usize,Vec<LoginInfo>),String>{
    let entries=load(path)?;let current=origin(url).filter(|s|s.starts_with("https://"));
    let matches=entries.iter().enumerate().filter(|(_,e)|Some(&e.origin)==current.as_ref()).map(|(i,e)|LoginInfo{id:i as u64,username:e.username.clone()}).collect();Ok((entries.len(),matches))
}
pub fn get(path:&Path,id:u64,url:&str)->Result<Login,String>{
    let current=origin(url).filter(|s|s.starts_with("https://")).ok_or("Заполнение доступно только на HTTPS-сайте")?;
    let mut entries=load(path)?;let i=usize::try_from(id).map_err(|_|"Неверный ID")?;
    if entries.get(i).map(|e|e.origin.as_str())!=Some(current.as_str()){return Err("Пароль не принадлежит текущему сайту".into())}
    Ok(entries.remove(i))
}
pub fn clear(path:&Path)->Result<(),String>{match fs::remove_file(path){Ok(())=>Ok(()),Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(()),Err(e)=>Err(e.to_string())}}

#[derive(Serialize)]
pub struct VaultEntry {pub id:u64,pub origin:String,pub username:String}
pub fn list(path:&Path)->Result<Vec<VaultEntry>,String>{Ok(load(path)?.iter().enumerate().map(|(i,e)|VaultEntry{id:i as u64,origin:e.origin.clone(),username:e.username.clone()}).collect())}
pub fn remove(path:&Path,id:u64)->Result<(),String>{let mut a=load(path)?;let i=id as usize;if i>=a.len(){return Err("Запись не найдена".into())}a.remove(i);save(path,&a)}
pub fn upsert(path:&Path,site:&str,username:&str,password:&str)->Result<(),String>{let site=origin(site).ok_or("Некорректный адрес")?;if password.is_empty()||password.len()>65536||username.len()>4096{return Err("Проверь данные".into())}let mut a=load(path)?;if let Some(e)=a.iter_mut().find(|e|e.origin==site&&e.username==username){e.password.zeroize();e.password=password.to_owned();}else{a.push(Login{origin:site,username:username.to_owned(),password:password.to_owned()});}save(path,&a)}

pub fn edit(path:&Path,id:u64,site:&str,username:&str,password:&str)->Result<(),String>{let site=origin(site).ok_or("Некорректный адрес")?;if password.len()>65536||username.len()>4096{return Err("Проверь данные".into())}let mut a=load(path)?;let i=id as usize;if i>=a.len(){return Err("Запись не найдена".into())}if a.iter().enumerate().any(|(j,e)|j!=i&&e.origin==site&&e.username==username){return Err("Такой аккаунт уже существует".into())}let e=&mut a[i];e.origin=site;e.username.zeroize();e.username=username.to_owned();if !password.is_empty(){e.password.zeroize();e.password=password.to_owned();}save(path,&a)}

// Only invoked after native Windows Hello confirms the specific user action.
pub fn get_confirmed(path:&Path,id:u64,site:&str,username:&str)->Result<Login,String>{let mut a=load(path)?;let i=id as usize;if i>=a.len()||a[i].origin!=site||a[i].username!=username{return Err("Запись изменилась; повтори подтверждение".into())}Ok(a.remove(i))}
