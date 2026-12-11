//! Chrome Web Store packages are handled separately from user downloads.
//! Only fetch from the Google update service; verify the CRX3 signature for the requested ID.
use std::{fs,io::{Read,Cursor,Write},path::{Path,PathBuf},time::Duration};
use sha2::{Sha256,Digest};
use base64::{Engine,engine::general_purpose::STANDARD};
use ring::signature;
use url::Url;

#[derive(Debug)]
pub struct Package{pub folder:PathBuf,pub name:String,pub version:String,pub permissions:String}
const MAX_PACKAGE:u64=48*1024*1024;
const MAX_UNPACK:u64=128*1024*1024;
pub fn valid_id(s:&str)->bool{s.len()==32&&s.bytes().all(|b|(b'a'..=b'p').contains(&b))}
pub fn store_page_id(s:&str)->Option<String>{let u=Url::parse(s).ok()?;if u.scheme()!="https"||u.host_str()!=Some("chromewebstore.google.com"){return None}let path=u.path();if !path.starts_with("/detail/"){return None}u.path_segments()?.find(|s|valid_id(s)).map(str::to_owned)}
fn google_host(u:&Url)->bool{u.scheme()=="https"&&u.username().is_empty()&&u.password().is_none()&&u.port().is_none()&&u.host_str().map(|h|h=="clients2.google.com"||h=="clients2.googleusercontent.com"||h.ends_with(".googleusercontent.com")||h.ends_with(".gvt1.com")||h=="chromewebstore.google.com").unwrap_or(false)}
pub fn store_download(s:&str)->bool{Url::parse(s).ok().map(|u|google_host(&u)&&(u.path().contains("/crx")||u.path().ends_with(".crx"))).unwrap_or(false)}
pub fn download_id(s:&str,p:&Path)->Option<String>{let u=Url::parse(s).ok()?;if !google_host(&u){return None}for (k,v) in u.query_pairs(){if k=="id"&&valid_id(&v){return Some(v.into_owned())}if k=="x"{for (k,v) in url::form_urlencoded::parse(v.as_bytes()){if k=="id"&&valid_id(&v){return Some(v.into_owned())}}}}let name=p.file_name()?.to_str()?;name.split(|c:char|!('a'..='p').contains(&c)).find(|x|valid_id(x)).map(str::to_owned)}
pub fn dangerous(p:&Path)->bool{matches!(p.extension().and_then(|v|v.to_str()).unwrap_or("").to_ascii_lowercase().as_str(),"exe"|"msi"|"msix"|"bat"|"cmd"|"ps1"|"vbs"|"vbe"|"js"|"jse"|"wsf"|"scr"|"com"|"lnk"|"reg"|"hta"|"dll"|"cpl"|"jar"|"iso"|"img"|"url")}
fn fail()->String{"Неверный или неподписанный пакет CRX3".into()}
fn varint(b:&[u8],i:&mut usize)->Result<u64,String>{let mut n=0u64;for shift in (0..64).step_by(7){let x=*b.get(*i).ok_or_else(fail)?;*i+=1;if shift==63&&x>1{return Err(fail())}n|=((x&127) as u64)<<shift;if x&128==0{return Ok(n)}}Err(fail())}
fn fields(b:&[u8])->Result<Vec<(u64,&[u8])>,String>{let mut i=0;let mut out=Vec::new();while i<b.len(){if out.len()>512{return Err(fail())}let key=varint(b,&mut i)?;let n=key>>3;if n==0{return Err(fail())}match key&7{0=>{varint(b,&mut i)?;},1=>{i=i.checked_add(8).filter(|x|*x<=b.len()).ok_or_else(fail)?;},2=>{let len=usize::try_from(varint(b,&mut i)?).map_err(|_|fail())?;let end=i.checked_add(len).filter(|x|*x<=b.len()).ok_or_else(fail)?;out.push((n,&b[i..end]));i=end;},5=>{i=i.checked_add(4).filter(|x|*x<=b.len()).ok_or_else(fail)?;},_=>return Err(fail())}}Ok(out)}
fn der<'a>(b:&'a[u8],i:&mut usize,tag:u8)->Option<&'a[u8]>{if *b.get(*i)?!=tag{return None}*i+=1;let x=*b.get(*i)?;*i+=1;let len=if x<128{x as usize}else{let count=(x&127)as usize;if count==0||count>4{return None}let mut n=0usize;for _ in 0..count{n=n.checked_mul(256)?.checked_add(*b.get(*i)? as usize)?;*i+=1;}n};let end=i.checked_add(len)?;let r=b.get(*i..end)?;*i=end;Some(r)}
fn key_bits(spki:&[u8])->Option<&[u8]>{let mut i=0;let seq=der(spki,&mut i,0x30)?;if i!=spki.len(){return None}i=0;der(seq,&mut i,0x30)?;let bits=der(seq,&mut i,3)?;if bits.first()!=Some(&0)||i!=seq.len(){return None}bits.get(1..)}
fn id_bytes(id:&str)->Vec<u8>{id.as_bytes().chunks_exact(2).map(|p|((p[0]-b'a')<<4)|(p[1]-b'a')).collect()}
fn verify<'a>(data:&'a[u8],id:&str)->Result<(&'a[u8],Vec<u8>),String>{
    if !valid_id(id)||data.get(..4)!=Some(&b"Cr24"[..])||data.get(4..8)!=Some(&[3,0,0,0][..]){return Err(fail())}
    let n=u32::from_le_bytes(data.get(8..12).ok_or_else(fail)?.try_into().map_err(|_|fail())?) as usize;
    if n==0||n>1024*1024{return Err(fail())}let header=data.get(12..12+n).ok_or_else(fail)?;let zip=data.get(12+n..).ok_or_else(fail)?;
    if !zip.starts_with(b"PK\x03\x04"){return Err(fail())}let f=fields(header)?;let signed=f.iter().find(|(k,_)|*k==10000).ok_or_else(fail)?.1;let idb=id_bytes(id);if fields(signed)?.iter().find(|(k,_)|*k==1).map(|(_,b)|*b)!=Some(idb.as_slice()){return Err(fail())}
    let mut message=Vec::with_capacity(20+signed.len()+zip.len());message.extend_from_slice(b"CRX3 SignedData\0");message.extend_from_slice(&(signed.len()as u32).to_le_bytes());message.extend_from_slice(signed);message.extend_from_slice(zip);
    for (kind,proof) in f{if !matches!(kind,2|3){continue}let parts=fields(proof)?;let Some((_,key))=parts.iter().find(|(k,_)|*k==1)else{continue};let Some((_,sig))=parts.iter().find(|(k,_)|*k==2)else{continue};if Sha256::digest(key)[..16]!=idb[..]{continue}let Some(bits)=key_bits(key)else{continue};let verified=if kind==2{signature::UnparsedPublicKey::new(&signature::RSA_PKCS1_2048_8192_SHA256,bits).verify(&message,sig)}else{signature::UnparsedPublicKey::new(&signature::ECDSA_P256_SHA256_ASN1,bits).verify(&message,sig)};if verified.is_ok(){return Ok((zip,key.to_vec()))}}
    Err("Подпись CRX не соответствует ID расширения".into())
}
fn unpack(root:&Path,id:&str,zip:&[u8],key:&[u8])->Result<Package,String>{
    let mut archive=zip::ZipArchive::new(Cursor::new(zip)).map_err(|_|"Повреждён ZIP внутри CRX")?;
    if archive.len()>10000{return Err("Слишком много файлов расширения".into())}
    let mut manifest=String::new();archive.by_name("manifest.json").map_err(|_|"Нет manifest.json")?.take(512*1024).read_to_string(&mut manifest).map_err(|_|"Неверный manifest.json")?;
    let mut value:serde_json::Value=serde_json::from_str(&manifest).map_err(|_|"Неверный manifest.json")?;
    let obj=value.as_object_mut().ok_or("Неверный manifest.json")?;let version=obj.get("version").and_then(|v|v.as_str()).ok_or("Нет версии расширения")?.to_owned();let raw_name=obj.get("name").and_then(|v|v.as_str()).ok_or("Нет названия расширения")?.to_owned();
    if !matches!(obj.get("manifest_version").and_then(|v|v.as_u64()),Some(2|3)){return Err("Неподдерживаемая версия манифеста".into())}
    let mut name=raw_name.clone();if let Some(token)=raw_name.strip_prefix("__MSG_").and_then(|v|v.strip_suffix("__")){let lang=obj.get("default_locale").and_then(|v|v.as_str()).unwrap_or("en");if lang.len()<32&&lang.chars().all(|c|c.is_ascii_alphanumeric()||c=='_'||c=='-'){let mut text=String::new();if let Ok(mut file)=archive.by_name(&format!("_locales/{lang}/messages.json")){let _=file.by_ref().take(512*1024).read_to_string(&mut text);if let Ok(json)=serde_json::from_str::<serde_json::Value>(&text){if let Some(v)=json.get(token).and_then(|v|v.get("message")).and_then(|v|v.as_str()){name=v.into()}}}}}
    let mut permissions=Vec::new();for k in ["permissions","host_permissions","optional_permissions","optional_host_permissions"]{if let Some(list)=obj.get(k).and_then(|v|v.as_array()){for v in list.iter().filter_map(|v|v.as_str()).take(100){permissions.push(format!("{k}: {}",v.chars().take(150).collect::<String>()));}}}
    if let Some(list)=obj.get("content_scripts").and_then(|v|v.as_array()){for v in list.iter().filter_map(|v|v.get("matches").and_then(|v|v.as_array())).flatten().filter_map(|v|v.as_str()).take(100){permissions.push(format!("content scripts: {v}"));}}
    permissions.sort();permissions.dedup();let shown=if permissions.is_empty(){"Не заявлены".into()}else{let mut p=permissions.iter().take(30).cloned().collect::<Vec<_>>().join("\n");if permissions.len()>30{p.push_str(&format!("\n… и ещё {}",permissions.len()-30));}p};
    // Pin the verified developer key, rather than deriving a different unpacked extension ID.
    obj.insert("key".into(),serde_json::Value::String(STANDARD.encode(key)));
    fs::create_dir_all(root).map_err(|e|e.to_string())?;let stamp=rand::random::<u64>();let folder=root.join(format!("{id}-{stamp:016x}"));fs::create_dir(&folder).map_err(|e|e.to_string())?;
    let result=(||->Result<(),String>{let mut total=0u64;for i in 0..archive.len(){let mut file=archive.by_index(i).map_err(|_|"Неверная запись ZIP")?;let rel=file.enclosed_name().ok_or("Небезопасный путь в CRX")?.to_path_buf();
        if rel.components().any(|c|{let v=c.as_os_str().to_string_lossy();v.contains(':')||v.contains('\\')||v.ends_with('.')||v.ends_with(' ')}){return Err("Небезопасный путь в CRX".into())}
        if rel.components().next().map(|c|c.as_os_str()=="_metadata").unwrap_or(false){continue}if file.unix_mode().map(|m|m&0o170000==0o120000).unwrap_or(false){return Err("Символьные ссылки запрещены".into())}total=total.checked_add(file.size()).filter(|n|*n<=MAX_UNPACK).ok_or("Распакованный пакет слишком большой")?;
        let dest=folder.join(rel);if file.is_dir(){fs::create_dir_all(&dest).map_err(|e|e.to_string())?;continue}if let Some(parent)=dest.parent(){fs::create_dir_all(parent).map_err(|e|e.to_string())?;}let mut out=fs::OpenOptions::new().write(true).create_new(true).open(dest).map_err(|e|e.to_string())?;let limit=file.size();let copied=std::io::copy(&mut file.by_ref().take(limit+1),&mut out).map_err(|e|e.to_string())?;if copied!=limit{return Err("Размер файла не совпадает".into())}out.flush().map_err(|e|e.to_string())?;}
        fs::write(folder.join("manifest.json"),serde_json::to_vec_pretty(&value).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;Ok(())})();
    if let Err(e)=result{let _=fs::remove_dir_all(&folder);return Err(e)}Ok(Package{folder,name:name.chars().filter(|c|!c.is_control()).take(120).collect(),version:version.chars().take(40).collect(),permissions:shown})
}
pub fn fetch(root:&Path,id:&str)->Result<Package,String>{if !valid_id(id){return Err("Некорректный ID расширения".into())}let mut url=Url::parse("https://clients2.google.com/service/update2/crx").map_err(|_|"URL магазина")?;url.query_pairs_mut().append_pair("response","redirect").append_pair("prodversion","140.0.0.0").append_pair("acceptformat","crx3").append_pair("x",&format!("id={id}&uc"));
    let agent=ureq::AgentBuilder::new().timeout(Duration::from_secs(30)).redirects(0).build();let mut result=None;for _ in 0..5{if !google_host(&url){return Err("Магазин перенаправил на недоверенный адрес".into())}let response=match agent.get(url.as_str()).call(){Ok(r)=>r,Err(ureq::Error::Status(_,r))=>r,Err(_)=>return Err("Не удалось связаться с магазином расширений".into())};if (300..400).contains(&response.status()){url=url.join(response.header("Location").ok_or("Нет адреса перенаправления")?).map_err(|_|"Неверное перенаправление")?;continue}if response.status()!=200{return Err(format!("Магазин вернул HTTP {}. Расширение может быть недоступно.",response.status()))}let mut data=Vec::new();response.into_reader().take(MAX_PACKAGE+1).read_to_end(&mut data).map_err(|_|"Скачивание CRX прервано")?;if data.len()as u64>MAX_PACKAGE{return Err("Пакет слишком большой".into())}result=Some(data);break}
    let data=result.ok_or("Слишком много перенаправлений")?;let (zip,key)=verify(&data,id)?;unpack(root,id,zip,&key)
}
