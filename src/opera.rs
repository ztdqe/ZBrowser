//! Read-only Opera GX migration. Never reads the Opera password database.
use crate::browser::{Entry, web_url};
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;
use std::{collections::{BTreeMap, HashSet}, fs, path::{Path, PathBuf}};

pub fn default_profile(browser:&str) -> Option<PathBuf> {
    let roaming=PathBuf::from(std::env::var_os("APPDATA")?);
    let local=PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    let root=match browser {
        "opera_gx"=>roaming.join("Opera Software/Opera GX Stable"),
        "opera"=>roaming.join("Opera Software/Opera Stable"),
        "chrome"=>local.join("Google/Chrome/User Data"),
        "edge"=>local.join("Microsoft/Edge/User Data"),
        "brave"=>local.join("BraveSoftware/Brave-Browser/User Data"),
        "vivaldi"=>local.join("Vivaldi/User Data"),
        "yandex"=>local.join("Yandex/YandexBrowser/User Data"),
        "chromium"=>local.join("Chromium/User Data"),
        "firefox"=>roaming.join("Mozilla/Firefox/Profiles"),
        "librewolf"=>roaming.join("librewolf/Profiles"),
        "waterfox"=>roaming.join("Waterfox/Profiles"),
        "tor"=>return None,
        _=>return None,
    };
    if let Ok(p)=profile_path(&root){return Some(p)}
    let mut profiles:Vec<_>=fs::read_dir(root).ok()?.filter_map(Result::ok).map(|e|e.path()).filter(|p|profile_path(p).is_ok()).collect();
    profiles.sort_by_key(|p|std::cmp::Reverse(p.join("places.sqlite").metadata().or_else(|_|p.join("History").metadata()).and_then(|m|m.modified()).ok()));
    profiles.into_iter().next()
}
pub fn profile_path(root:&Path)->Result<PathBuf,String>{
    for p in [root.to_path_buf(),root.join("Default")] {
        if p.join("Bookmarks").is_file() || p.join("History").is_file() || p.join("Sessions").is_dir() || p.join("places.sqlite").is_file() {return Ok(p)}
    }
    Err("Папка профиля не найдена. Выбери папку конкретного профиля.".into())
}
fn read_limited(p:&Path, max:u64)->Result<Vec<u8>,String>{
    use std::io::Read;
    let f=fs::File::open(p).map_err(|e|e.to_string())?;
    let mut b=Vec::new();f.take(max+1).read_to_end(&mut b).map_err(|e|e.to_string())?;
    if b.len() as u64>max {return Err("Файл слишком большой".into())} Ok(b)
}
fn walk(v:&Value, path:&str, out:&mut Vec<Entry>, depth:usize){
    if depth>64 || out.len()>=20000{return}
    let name=v["name"].as_str().unwrap_or("");
    if let Some(u)=v["url"].as_str().filter(|u|web_url(u)) {
        out.push(Entry{title:if name.is_empty(){u.to_owned()}else{name.to_owned()},url:u.to_owned(),folder:path.to_owned(),visited:0,pinned:false});
    } else if let Some(children)=v["children"].as_array(){
        let next=if path.is_empty(){name.to_owned()}else if name.is_empty(){path.to_owned()}else{format!("{path} / {name}")};
        for c in children {walk(c,&next,out,depth+1)}
    }
}
pub fn bookmarks(p:&Path)->Result<Vec<Entry>,String>{
    if p.join("places.sqlite").is_file(){return firefox_entries(p,true)}
    let data=read_limited(&p.join("Bookmarks"),64*1024*1024)?;
    let v:Value=serde_json::from_slice(&data).map_err(|e|e.to_string())?;
    let roots=v["roots"].as_object().ok_or("Неизвестный формат закладок")?;
    let mut out=Vec::new();for root in roots.values(){walk(root,"",&mut out,0)} Ok(out)
}
pub fn history(p:&Path)->Result<Vec<Entry>,String>{
    if p.join("places.sqlite").is_file(){return firefox_entries(p,false)}
    let db=Connection::open_with_flags(p.join("History"),OpenFlags::SQLITE_OPEN_READ_ONLY|OpenFlags::SQLITE_OPEN_NO_MUTEX).map_err(|e|e.to_string())?;
    let mut q=db.prepare("SELECT url, COALESCE(title,''), MAX(0,(last_visit_time-11644473600000000)/1000) FROM urls WHERE hidden=0 ORDER BY last_visit_time DESC LIMIT 10000").map_err(|e|e.to_string())?;
    let rows=q.query_map([],|r|Ok(Entry{url:r.get(0)?,title:r.get(1)?,folder:String::new(),visited:r.get(2)?,pinned:false})).map_err(|e|e.to_string())?;
    let mut out=Vec::new();for e in rows {let e=e.map_err(|e|e.to_string())?;if web_url(&e.url){out.push(e)}} Ok(out)
}
#[derive(Default)]
struct SavedTab{window:Option<i32>,order:i32,selected:Option<i32>,nav:BTreeMap<i32,Entry>}
fn i32at(b:&[u8],i:usize)->Option<i32>{Some(i32::from_le_bytes(b.get(i..i.checked_add(4)?)?.try_into().ok()?))}
fn read_pickle_string(b:&[u8],i:&mut usize,wide:bool)->Option<String>{
    let n=usize::try_from(i32at(b,*i)?).ok()?;*i+=4;
    let len=n.checked_mul(if wide{2}else{1})?;let end=i.checked_add(len)?;
    let raw=b.get(*i..end)?;*i=end.checked_add(3)? & !3;
    if wide{Some(String::from_utf16_lossy(&raw.chunks_exact(2).map(|p|u16::from_le_bytes([p[0],p[1]])).collect::<Vec<_>>()))}else{String::from_utf8(raw.to_vec()).ok()}
}
fn parse_session(b:&[u8])->Result<Vec<Entry>,String>{
    if b.get(..4)!=Some(b"SNSS".as_slice()) || !matches!(i32at(b,4),Some(1|3)){return Err("Неподдерживаемый или зашифрованный формат сессии".into())}
    let mut tabs:BTreeMap<i32,SavedTab>=BTreeMap::new();let mut closed=HashSet::new();let mut pos=8;
    while pos+2<=b.len(){
        let n=u16::from_le_bytes([b[pos],b[pos+1]]) as usize;pos+=2;
        if n==0 || pos+n>b.len(){return Err("Неполный файл сессии; закрой исходный браузер и повтори".into())}
        let cmd=b[pos];let p=&b[pos+1..pos+n];pos+=n;
        match cmd {
            0=>{if let (Some(w),Some(t))=(i32at(p,0),i32at(p,4)){closed.remove(&w);tabs.entry(t).or_default().window=Some(w);}},
            2=>{if let (Some(t),Some(o))=(i32at(p,0),i32at(p,4)){tabs.entry(t).or_default().order=o;}},
            6=>{if let (Some(size),Some(t),Some(idx))=(i32at(p,0),i32at(p,4),i32at(p,8)){
                if size<0 || size as usize+4!=p.len(){continue} let mut i=12;
                if let Some(url)=read_pickle_string(p,&mut i,false){let title=read_pickle_string(p,&mut i,true).unwrap_or_default();
                    // Keep non-web navigations too, so selecting one doesn't import an older URL.
                    tabs.entry(t).or_default().nav.insert(idx,Entry{title,url,folder:String::new(),visited:0,pinned:false});}
            }},
            7=>{if let (Some(t),Some(idx))=(i32at(p,0),i32at(p,4)){tabs.entry(t).or_default().selected=Some(idx);}},
            16=>{if let Some(t)=i32at(p,0){tabs.remove(&t);}},
            17=>{if let Some(w)=i32at(p,0){closed.insert(w);}},
            5=>{if let (Some(t),Some(idx))=(i32at(p,0),i32at(p,4)){tabs.entry(t).or_default().nav.retain(|i,_|*i<idx);}},
            11=>{if let (Some(t),Some(count))=(i32at(p,0),i32at(p,4)){prune(tabs.entry(t).or_default(),0,count);}},
            24=>{if let (Some(t),Some(idx),Some(count))=(i32at(p,0),i32at(p,4),i32at(p,8)){prune(tabs.entry(t).or_default(),idx,count);}},
            _=>{}
        }
    }
    let mut ordered:Vec<_>=tabs.into_values().filter(|t|t.window.is_some_and(|w|!closed.contains(&w))).collect();ordered.sort_by_key(|t|(t.window,t.order));
    Ok(ordered.into_iter().filter_map(|t|{let e=match t.selected{Some(i)=>t.nav.get(&i),None=>t.nav.values().next_back()}?;web_url(&e.url).then(||e.clone())}).collect())
}
fn prune(t:&mut SavedTab,idx:i32,count:i32){
    if idx<0||count<=0{return}let end=idx.saturating_add(count);
    t.nav=std::mem::take(&mut t.nav).into_iter().filter_map(|(i,e)|if i<idx{Some((i,e))}else if i>=end{Some((i-count,e))}else{None}).collect();
    if let Some(i)=t.selected{t.selected=Some(if i>=end{i-count}else if i>=idx{idx.saturating_sub(1)}else{i});}
}
pub fn tabs(p:&Path)->Result<Vec<Entry>,String>{
    if p.join("places.sqlite").is_file(){return firefox_tabs(p)}
    let mut files:Vec<_>=fs::read_dir(p.join("Sessions")).into_iter().flatten().filter_map(Result::ok).filter_map(|e|{let n=e.file_name();let n=n.to_str()?.strip_prefix("Session_")?.parse::<u64>().ok()?;Some((n,e.path()))}).collect();
    files.sort_by_key(|(n,_)|std::cmp::Reverse(*n));
    let path=files.first().map(|(_,p)|p.clone()).or_else(||{let p=p.join("Current Session");p.is_file().then_some(p)}).ok_or("Файл сессии не найден")?;
    parse_session(&read_limited(&path,64*1024*1024)?)
}
#[cfg(test)]
mod tests{
    use super::*;
    fn cmd(out:&mut Vec<u8>,id:u8,p:&[u8]){out.extend(((p.len()+1)as u16).to_le_bytes());out.push(id);out.extend(p);}
    fn ints(a:&[i32])->Vec<u8>{a.iter().flat_map(|x|x.to_le_bytes()).collect()}
    fn nav(out:&mut Vec<u8>,t:i32,i:i32,u:&str){let mut p=ints(&[0,t,i,u.len()as i32]);p.extend(u.as_bytes());while p.len()%4!=0{p.push(0)}p.extend(0i32.to_le_bytes());let n=(p.len()-4)as i32;p[..4].copy_from_slice(&n.to_le_bytes());cmd(out,6,&p);}
    #[test]fn selected_not_closed(){let mut b=b"SNSS\x03\0\0\0".to_vec();cmd(&mut b,0,&ints(&[1,10]));cmd(&mut b,0,&ints(&[1,11]));nav(&mut b,10,0,"https://example.com/a");nav(&mut b,10,1,"https://example.com/b");nav(&mut b,11,0,"https://example.org");cmd(&mut b,7,&ints(&[10,0]));cmd(&mut b,16,&ints(&[11]));let r=parse_session(&b).unwrap();assert_eq!(r.len(),1);assert_eq!(r[0].url,"https://example.com/a");}
    #[test]fn encrypted_rejected(){assert!(parse_session(b"SNSS\x05\0\0\0").is_err());}
}

fn firefox_entries(p:&Path,bookmarks:bool)->Result<Vec<Entry>,String>{
    let db=Connection::open_with_flags(p.join("places.sqlite"),OpenFlags::SQLITE_OPEN_READ_ONLY|OpenFlags::SQLITE_OPEN_NO_MUTEX).map_err(|e|e.to_string())?;
    let sql=if bookmarks {"WITH RECURSIVE folders(id,path,depth) AS (SELECT id,COALESCE(title,''),0 FROM moz_bookmarks WHERE type=2 AND parent=0 UNION ALL SELECT b.id,CASE WHEN f.path='' THEN COALESCE(b.title,'') ELSE f.path || ' / ' || COALESCE(b.title,'') END,f.depth+1 FROM moz_bookmarks b JOIN folders f ON b.parent=f.id WHERE b.type=2 AND f.depth<64) SELECT p.url,COALESCE(b.title,p.title,''),COALESCE(f.path,''),0 FROM moz_bookmarks b JOIN moz_places p ON b.fk=p.id LEFT JOIN folders f ON f.id=b.parent WHERE b.type=1 LIMIT 20000"}else{"SELECT url,COALESCE(title,''),'',MAX(0,COALESCE(last_visit_date,0)/1000) FROM moz_places WHERE visit_count>0 AND hidden=0 ORDER BY last_visit_date DESC LIMIT 10000"};
    let mut q=db.prepare(sql).map_err(|e|e.to_string())?;
    let rows=q.query_map([],|r|Ok(Entry{url:r.get(0)?,title:r.get(1)?,folder:r.get(2)?,visited:r.get(3)?,pinned:false})).map_err(|e|e.to_string())?;
    let mut out=Vec::new();for row in rows{let e=row.map_err(|e|e.to_string())?;if web_url(&e.url){out.push(e)}}Ok(out)
}
fn moz_lz4(b:&[u8])->Result<Vec<u8>,String>{
    let err=||"Некорректная сессия Firefox".to_owned();
    if !b.starts_with(b"mozLz40\0"){return Err(err())}
    let size=u32::from_le_bytes(b.get(8..12).ok_or_else(err)?.try_into().map_err(|_|err())?) as usize;
    if size>64*1024*1024{return Err(err())}
    let mut out=Vec::with_capacity(size);let mut i=12;
    fn length(b:&[u8],i:&mut usize,base:usize)->Option<usize>{let mut n=base;if base==15{loop{let v=*b.get(*i)? as usize;*i+=1;n=n.checked_add(v)?;if v!=255{break}}}Some(n)}
    while i<b.len(){let t=b[i];i+=1;let n=length(b,&mut i,(t>>4)as usize).ok_or_else(err)?;let end=i.checked_add(n).ok_or_else(err)?;if out.len()+n>size{return Err(err())}out.extend_from_slice(b.get(i..end).ok_or_else(err)?);i=end;if i==b.len(){break}
        let off=u16::from_le_bytes(b.get(i..i+2).ok_or_else(err)?.try_into().map_err(|_|err())?)as usize;i+=2;let n=length(b,&mut i,(t&15)as usize).ok_or_else(err)?+4;if off==0||off>out.len()||out.len()+n>size{return Err(err())}for _ in 0..n{out.push(out[out.len()-off]);}
    }if out.len()!=size{return Err(err())}Ok(out)
}
fn firefox_tabs(p:&Path)->Result<Vec<Entry>,String>{
    let paths=[p.join("sessionstore.jsonlz4"),p.join("sessionstore-backups/recovery.jsonlz4"),p.join("sessionstore-backups/previous.jsonlz4")];
    let file=paths.iter().find(|f|f.is_file()).ok_or("Сессия Firefox не найдена")?;
    let v:Value=serde_json::from_slice(&moz_lz4(&read_limited(file,64*1024*1024)?)?).map_err(|e|e.to_string())?;
    let mut out=Vec::new();for w in v["windows"].as_array().ok_or("Нет окон в сессии")?{if let Some(ts)=w["tabs"].as_array(){for t in ts{let idx=t["index"].as_u64().unwrap_or(1).saturating_sub(1) as usize;let e=&t["entries"][idx];if let Some(u)=e["url"].as_str().filter(|u|web_url(u)){out.push(Entry{url:u.into(),title:e["title"].as_str().unwrap_or(u).into(),folder:String::new(),visited:0,pinned:false})}}}}Ok(out)
}
pub fn text_tabs(p:&Path)->Result<Vec<Entry>,String>{let b=read_limited(p,8*1024*1024)?;let s=String::from_utf8_lossy(&b);Ok(s.lines().map(str::trim).filter(|u|web_url(u)).take(10000).map(|u|Entry{url:u.into(),title:u.into(),folder:String::new(),visited:0,pinned:false}).collect())}
fn entities(s:&str)->String{let mut result=String::new();let mut rest=s;while let Some(i)=rest.find('&'){result.push_str(&rest[..i]);rest=&rest[i..];if let Some(j)=rest.find(';').filter(|j|*j<16){let name=&rest[1..j];let c=match name{"amp"=>Some('&'),"quot"=>Some('"'),"apos"|"#39"=>Some('\''),"lt"=>Some('<'),"gt"=>Some('>'),_=>name.strip_prefix("#x").and_then(|x|u32::from_str_radix(x,16).ok()).or_else(||name.strip_prefix('#').and_then(|x|x.parse().ok())).and_then(char::from_u32)};if let Some(c)=c{result.push(c);rest=&rest[j+1..];continue}}result.push('&');rest=&rest[1..];}result.push_str(rest);result}
pub fn html_bookmarks(p:&Path)->Result<Vec<Entry>,String>{
    let b=read_limited(p,64*1024*1024)?;let s=String::from_utf8_lossy(&b);let lower=s.to_ascii_lowercase();let mut at=0;let mut out=Vec::new();let mut folders:Vec<String>=Vec::new();let mut pending=None;
    while let Some(rel)=lower[at..].find('<'){let start=at+rel;let Some(end)=lower[start..].find('>').map(|x|start+x)else{break};let tag=&lower[start+1..end];at=end+1;
        if tag.starts_with("h3") {if let Some(close)=lower[at..].find("</h3>"){pending=Some(entities(s[at..at+close].trim()));}}
        else if tag=="dl"||tag.starts_with("dl "){folders.push(pending.take().unwrap_or_default());}
        else if tag=="/dl"{folders.pop();}
        else if tag.starts_with("a "){if let Some(h)=tag.find("href="){let raw=&s[start+1+h+5..end];let raw=raw.trim_start();let url=if raw.starts_with('"')||raw.starts_with('\''){let quote=raw.as_bytes()[0] as char;raw[1..].split(quote).next().unwrap_or("")}else{raw.split_whitespace().next().unwrap_or("")};let url=entities(url);if web_url(&url){let title=lower[at..].find("</a>").map(|x|entities(s[at..at+x].trim())).unwrap_or_else(||url.clone());out.push(Entry{url,title,folder:folders.iter().filter(|f|!f.is_empty()).cloned().collect::<Vec<_>>().join(" / "),visited:0,pinned:false});if out.len()>=20000{break}}}}
    }Ok(out)
}
