//! A local per-window mailbox; never transfer private tabs. The source retains the tab until acknowledged.
use serde::{Deserialize,Serialize};
use std::{fs,path::{Path,PathBuf},time::{SystemTime,UNIX_EPOCH}};
#[derive(Serialize,Deserialize)]
pub struct Item{pub token:String,pub url:String,pub title:String,pub pinned:bool,pub muted:bool,created:u64}
#[repr(C)]struct Pt{x:i32,y:i32}
#[link(name="user32")]extern "system"{fn SetPropW(h:isize,n:*const u16,d:isize)->i32;fn GetPropW(h:isize,n:*const u16)->isize;fn GetCursorPos(p:*mut Pt)->i32;fn WindowFromPoint(p:Pt)->isize;fn GetAncestor(h:isize,f:u32)->isize;fn ScreenToClient(h:isize,p:*mut Pt)->i32;fn GetDpiForWindow(h:isize)->u32;fn BringWindowToTop(h:isize)->i32;fn SetForegroundWindow(h:isize)->i32;}
fn prop()->Vec<u16>{"ZBrowserNormalWindow036".encode_utf16().chain(Some(0)).collect()}
fn now()->u64{SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()}
pub fn register(h:isize){unsafe{SetPropW(h,prop().as_ptr(),std::process::id()as isize);}}
pub fn foreground(h:isize){unsafe{BringWindowToTop(h);SetForegroundWindow(h);}}
pub fn over_topbar(h:isize)->bool{let mut p=Pt{x:0,y:0};unsafe{if GetCursorPos(&mut p)==0||ScreenToClient(h,&mut p)==0{return false}let dpi=GetDpiForWindow(h).max(96)as f64/96.0;let hit=GetAncestor(WindowFromPoint({let mut q=Pt{x:0,y:0};GetCursorPos(&mut q);q}),2);hit==h&&p.y>=0&&p.x>=0&&(p.y as f64)<=49.0*dpi}}
pub fn target(current:isize)->Option<u32>{let mut p=Pt{x:0,y:0};unsafe{if GetCursorPos(&mut p)==0{return None}let other=GetAncestor(WindowFromPoint(Pt{x:p.x,y:p.y}),2);if other==0||other==current{return None}let pid=GetPropW(other,prop().as_ptr());if pid<=0||pid>u32::MAX as isize{return None}if ScreenToClient(other,&mut p)==0{return None}let scale=(GetDpiForWindow(other).max(96)as f64)/96.0;if p.y<0||p.y as f64>49.0*scale||p.x<0{return None}Some(pid as u32)}}
fn dir(root:&Path,pid:u32)->PathBuf{root.join("TabTransfer").join(pid.to_string())}
fn valid(token:&str)->bool{token.len()==32&&token.bytes().all(|b|b.is_ascii_hexdigit())}
fn ack_path(root:&Path,token:&str)->PathBuf{root.join("TabTransfer").join(format!("{token}.ack"))}
pub fn send(root:&Path,pid:u32,url:&str,title:&str,pinned:bool,muted:bool)->Result<PathBuf,String>{let d=dir(root,pid);fs::create_dir_all(&d).map_err(|e|e.to_string())?;let token=format!("{:032x}",rand::random::<u128>());let item=Item{token:token.clone(),url:url.into(),title:title.into(),pinned,muted,created:now()};let tmp=d.join(format!("{token}.tmp"));fs::write(&tmp,serde_json::to_vec(&item).map_err(|e|e.to_string())?).and_then(|_|fs::rename(tmp,d.join(format!("{token}.json")))).map_err(|e|e.to_string())?;Ok(ack_path(root,&token))}
pub fn receive(root:&Path)->Vec<Item>{let d=dir(root,std::process::id());let Ok(entries)=fs::read_dir(d)else{return vec![]};let mut result=Vec::new();for e in entries.flatten().take(30){let p=e.path();if p.extension().and_then(|x|x.to_str())!=Some("json"){continue}if let Ok(m)=fs::metadata(&p){if m.len()<=32768{if let Ok(b)=fs::read(&p){if let Ok(v)=serde_json::from_slice::<Item>(&b){if valid(&v.token)&&now().saturating_sub(v.created)<=5&&v.url.len()<=8192{result.push(v);}}}}}let _=fs::remove_file(p);}result}
pub fn ack(root:&Path,token:&str){if valid(token){let _=fs::write(ack_path(root,token),b"ok");}}

fn primary_prop()->Vec<u16>{"ZBrowserPrimaryWindow0311".encode_utf16().chain(Some(0)).collect()}
pub fn register_primary(h:isize){unsafe{SetPropW(h,primary_prop().as_ptr(),std::process::id()as isize);}}
pub fn allow_primary_foreground(){#[link(name="user32")]extern "system"{fn EnumWindows(cb:extern "system" fn(isize,isize)->i32,arg:isize)->i32;fn AllowSetForegroundWindow(pid:u32)->i32;}extern "system" fn cb(hwnd:isize,arg:isize)->i32{unsafe{let pid=GetPropW(hwnd,primary_prop().as_ptr());if pid>0&&pid<=u32::MAX as isize{*(arg as *mut u32)=pid as u32;return 0}}1}let mut pid=0u32;unsafe{EnumWindows(cb,(&mut pid as *mut u32) as isize);if pid!=0{AllowSetForegroundWindow(pid);}}}
