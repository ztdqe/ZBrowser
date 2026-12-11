//! Desktop OAuth: external browser, loopback only, PKCE S256 and state.
//! No passwords, refresh tokens, or access tokens are stored in the browser profile.
use base64::{engine::general_purpose::{URL_SAFE_NO_PAD},Engine};
use rand::{rngs::OsRng,RngCore};
use sha2::{Sha256,Digest};
use serde::{Deserialize,Serialize};
use serde_json::Value;
use std::{io::{Read,Write},net::TcpListener,path::Path,time::{Duration,Instant}};
use url::Url;
use zeroize::Zeroizing;
#[derive(Default,Deserialize,Serialize)]
#[serde(default)]
struct Config {google_client_id:String,google_client_secret:String,yandex_client_id:String}
const DEFAULT_CLIENT_ID:&str="206116213246-0i2lae81c1hgc7s8av759mtps1cvvbc9.apps.googleusercontent.com";
fn config(path:&Path)->Config{let mut c:Config=std::fs::read(path).ok().and_then(|b|serde_json::from_slice(&b).ok()).unwrap_or_default();if c.google_client_id.trim().is_empty(){c.google_client_id=DEFAULT_CLIENT_ID.into();}c}
pub fn available(path:&Path)->(bool,bool){let c=config(path);(!c.google_client_id.trim().is_empty()&&!c.google_client_secret.trim().is_empty(),false)}
// Import the developer's desktop-client JSON locally; never package or transmit the file.
pub fn import_google(source:&Path,target:&Path)->Result<(),String>{
    let bytes=Zeroizing::new(std::fs::read(source).map_err(|e|e.to_string())?);if bytes.len()>65536{return Err("Неверный файл OAuth".into())}
    let v:Value=serde_json::from_slice(&bytes).map_err(|_|"Неверный JSON OAuth")?;let d=v.get("installed").ok_or("Выбери JSON клиента Desktop app")?;
    let id=d.get("client_id").and_then(Value::as_str).ok_or("Нет Client ID")?;let secret=d.get("client_secret").and_then(Value::as_str).ok_or("Нет Client Secret")?;
    if !id.ends_with(".apps.googleusercontent.com")||id.len()>300||secret.is_empty()||secret.len()>300{return Err("Неверные данные клиента".into())}
    let c=Config{google_client_id:id.into(),google_client_secret:secret.into(),yandex_client_id:String::new()};let tmp=target.with_extension("tmp");let json=Zeroizing::new(serde_json::to_vec(&c).map_err(|_|"Ошибка OAuth JSON")?);std::fs::write(&tmp,&*json).map_err(|e|e.to_string())?;std::fs::rename(tmp,target).map_err(|e|e.to_string())
}
fn random()->String{let mut b=[0u8;32];OsRng.fill_bytes(&mut b);URL_SAFE_NO_PAD.encode(b)}
fn open_browser(url:&str)->Result<(),String>{
    for key in ["ProgramFiles(x86)","ProgramFiles","LOCALAPPDATA"]{if let Some(root)=std::env::var_os(key){let exe=std::path::PathBuf::from(root).join("Microsoft/Edge/Application/msedge.exe");if exe.is_file(){return std::process::Command::new(exe).arg(url).spawn().map(|_|()).map_err(|e|e.to_string())}}}
    Err("Для официального OAuth нужен внешний Microsoft Edge".into())
}
fn avatar(agent:&ureq::Agent,link:&str)->String{
    let Ok(url)=Url::parse(link)else{return String::new()};let h=url.host_str().unwrap_or("");
    if url.scheme()!="https"||!(h.ends_with(".googleusercontent.com")||h=="avatars.yandex.net"){return String::new()}
    let Ok(r)=agent.get(link).call()else{return String::new()};let mime=r.header("Content-Type").unwrap_or("").split(';').next().unwrap_or("").to_owned();
    if !matches!(mime.as_str(),"image/png"|"image/jpeg"|"image/webp"){return String::new()}
    let mut b=Vec::new();if r.into_reader().take(524289).read_to_end(&mut b).is_err()||b.len()>524288{return String::new()}
    crate::avatar::normalize(&b).unwrap_or_default()
}
pub fn sign_in(path:&Path,provider:&str)->Result<(String,String,String,String),String>{
    let c=config(path);let google=provider=="google";
    if !google&&provider!="yandex"{return Err("Неизвестный провайдер".into())}
    let id=if google{&c.google_client_id}else{&c.yandex_client_id};if id.trim().is_empty(){return Err("Сначала настрой OAuth-клиент (см. README и oauth.example.json)".into())}
    let listener=TcpListener::bind(("127.0.0.1",if google{0}else{8765})).map_err(|_|"Не удалось открыть локальный порт OAuth")?;
    listener.set_nonblocking(true).map_err(|_|"Ошибка OAuth listener")?;
    let redirect=format!("http://127.0.0.1:{}/callback",listener.local_addr().map_err(|_|"Ошибка адреса OAuth")?.port());
    let state=random();let verifier=Zeroizing::new(random());let challenge=URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let mut auth=Url::parse(if google{"https://accounts.google.com/o/oauth2/v2/auth"}else{"https://oauth.yandex.ru/authorize"}).map_err(|_|"OAuth URL")?;
    auth.query_pairs_mut().append_pair("client_id",id).append_pair("redirect_uri",&redirect).append_pair("response_type","code").append_pair("scope",if google{"openid profile email"}else{"login:info login:avatar"}).append_pair("state",&state).append_pair("code_challenge",&challenge).append_pair("code_challenge_method","S256");
    if google{auth.query_pairs_mut().append_pair("prompt","select_account");}
    open_browser(auth.as_str())?;
    let start=Instant::now();let code=loop{
        if start.elapsed()>Duration::from_secs(180){return Err("Время входа истекло".into())}
        match listener.accept(){Ok((mut s,_))=>{
            let _=s.set_read_timeout(Some(Duration::from_secs(2)));let _=s.set_write_timeout(Some(Duration::from_secs(2)));let mut buf=[0u8;8192];let n=s.read(&mut buf).unwrap_or(0);
            let line=String::from_utf8_lossy(&buf[..n]);let target=line.lines().next().and_then(|l|{let mut p=l.split_whitespace();if p.next()==Some("GET"){p.next()}else{None}}).unwrap_or("");
            let parsed=Url::parse(&format!("http://127.0.0.1{target}")).ok();
            let valid=parsed.as_ref().filter(|u|u.path()=="/callback"&&u.query_pairs().any(|(k,v)|k=="state"&&v==state));
            let body=if valid.is_some(){"Authorization received. You can close this tab and return to Z Browser."}else{"Invalid callback."};
            let _=write!(s,"HTTP/1.1 {}\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",if valid.is_some(){"200 OK"}else{"400 Bad Request"},body.len(),body);
            if let Some(u)=valid{if let Some((_,code))=u.query_pairs().find(|(k,_)|k=="code"){break Zeroizing::new(code.into_owned())}return Err("Вход отменён или отклонён".into())}
        },Err(e) if e.kind()==std::io::ErrorKind::WouldBlock=>std::thread::sleep(Duration::from_millis(100)),Err(_)=>return Err("Ошибка локального OAuth callback".into())}
    };
    drop(listener);
    let agent=ureq::AgentBuilder::new().timeout(Duration::from_secs(15)).redirects(0).build();
    let mut fields=vec![("grant_type","authorization_code"),("client_id",id.as_str()),("redirect_uri",redirect.as_str()),("code",code.as_str()),("code_verifier",verifier.as_str())];
    if google&&!c.google_client_secret.is_empty(){fields.push(("client_secret",c.google_client_secret.as_str()));}
    let token:Value=agent.post(if google{"https://oauth2.googleapis.com/token"}else{"https://oauth.yandex.ru/token"}).send_form(&fields).map_err(|_|"OAuth: не удалось обменять код. Проверь настройки клиента.")?.into_json().map_err(|_|"Ошибка ответа OAuth")?;
    let access=Zeroizing::new(token.get("access_token").and_then(Value::as_str).ok_or("OAuth не вернул токен")?.to_owned());drop(token);
    let info:Value=agent.get(if google{"https://openidconnect.googleapis.com/v1/userinfo"}else{"https://login.yandex.ru/info?format=json"}).set("Authorization",&format!("{} {}",if google{"Bearer"}else{"OAuth"},access.as_str())).call().map_err(|_|"Не удалось получить профиль")?.into_json().map_err(|_|"Ошибка профиля OAuth")?;
    let name=info.get(if google{"name"}else{"display_name"}).and_then(Value::as_str).unwrap_or("User").chars().filter(|c|!c.is_control()).take(64).collect::<String>();
    let pic=if google{info.get("picture").and_then(Value::as_str).unwrap_or("").to_owned()}else{info.get("default_avatar_id").and_then(Value::as_str).filter(|s|s.chars().all(|c|c.is_ascii_alphanumeric()||c=='-'||c=='/'||c=='_')).map(|s|format!("https://avatars.yandex.net/get-yapic/{s}/islands-200")).unwrap_or_default()};
    Ok((name,avatar(&agent,&pic),provider.into(),info.get("email").and_then(Value::as_str).unwrap_or("").to_owned()))
}
