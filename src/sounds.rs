// Embedded WAVs: all original sound packs plus user supplied pair.
pub fn valid(id: &str) -> bool { matches!(id, "user_wav"|"custom"|"soft_click"|"deep_tap"|"mechanical"|"air_touch"|"glass"|"ceramic"|"crystal"|"satin"|"paper_snap"|"frosted_glass"|"tactile_switch"|"porcelain"|"soft_bubble"|"crisp_bubble"|"juicy_pop") }
pub fn play(id: &str, opening: bool, volume: u8, root: &std::path::Path) {
    #[link(name="winmm")] extern "system" {fn PlaySoundW(sound:*const u16,module:isize,flags:u32)->i32;}
    let pair: (&[u8], &[u8]) = match id {
        "soft_click" => (include_bytes!("../assets/sounds/soft_click-open.wav"), include_bytes!("../assets/sounds/soft_click-close.wav")),
        "deep_tap" => (include_bytes!("../assets/sounds/deep_tap-open.wav"), include_bytes!("../assets/sounds/deep_tap-close.wav")),
        "mechanical" => (include_bytes!("../assets/sounds/mechanical-open.wav"), include_bytes!("../assets/sounds/mechanical-close.wav")),
        "air_touch" => (include_bytes!("../assets/sounds/air_touch-open.wav"), include_bytes!("../assets/sounds/air_touch-close.wav")),
        "glass" => (include_bytes!("../assets/sounds/glass-open.wav"), include_bytes!("../assets/sounds/glass-close.wav")),
        "ceramic" => (include_bytes!("../assets/sounds/ceramic-open.wav"), include_bytes!("../assets/sounds/ceramic-close.wav")),
        "crystal" => (include_bytes!("../assets/sounds/crystal-open.wav"), include_bytes!("../assets/sounds/crystal-close.wav")),
        "satin" => (include_bytes!("../assets/sounds/satin-open.wav"), include_bytes!("../assets/sounds/satin-close.wav")),
        "paper_snap" => (include_bytes!("../assets/sounds/paper_snap-open.wav"), include_bytes!("../assets/sounds/paper_snap-close.wav")),
        "frosted_glass" => (include_bytes!("../assets/sounds/frosted_glass-open.wav"), include_bytes!("../assets/sounds/frosted_glass-close.wav")),
        "tactile_switch" => (include_bytes!("../assets/sounds/tactile_switch-open.wav"), include_bytes!("../assets/sounds/tactile_switch-close.wav")),
        "porcelain" => (include_bytes!("../assets/sounds/porcelain-open.wav"), include_bytes!("../assets/sounds/porcelain-close.wav")),
        "soft_bubble" => (include_bytes!("../assets/sounds/soft_bubble-open.wav"), include_bytes!("../assets/sounds/soft_bubble-close.wav")),
        "crisp_bubble" => (include_bytes!("../assets/sounds/crisp_bubble-open.wav"), include_bytes!("../assets/sounds/crisp_bubble-close.wav")),
        "juicy_pop" => (include_bytes!("../assets/sounds/juicy_pop-open.wav"), include_bytes!("../assets/sounds/juicy_pop-close.wav")),
        _ => (include_bytes!("../assets/sounds/custom-open.wav"), include_bytes!("../assets/sounds/custom-close.wav")),
    };
    if volume==0{return;}
    let mut bytes=if id=="user_wav" {match std::fs::read(user_path(root,opening)){Ok(b)=>b,Err(_)=>(if opening{include_bytes!("../assets/sounds/ceramic-open.wav").as_slice()}else{include_bytes!("../assets/sounds/ceramic-close.wav").as_slice()}).to_vec()}}else{(if opening{pair.0}else{pair.1}).to_vec()};
    let Some((start,end))=pcm_data(&bytes) else{return};
    for sample in bytes[start..end].chunks_exact_mut(2){let v=i16::from_le_bytes([sample[0],sample[1]]) as i32;sample.copy_from_slice(&((v*volume.min(100) as i32/100) as i16).to_le_bytes());}
    // Asynchronous PlaySound requires its memory buffer to outlive playback.
    static BUFFER: std::sync::Mutex<Option<Vec<u8>>>=std::sync::Mutex::new(None);
    if let Ok(mut held)=BUFFER.lock(){unsafe{PlaySoundW(std::ptr::null(),0,0);};*held=Some(bytes);if let Some(b)=held.as_ref(){unsafe{PlaySoundW(b.as_ptr().cast(),0,0x0007);}}}

}

fn pcm_data(b:&[u8])->Option<(usize,usize)>{
    if b.len()<44||b.len()>2_000_000||b.get(..4)?!=b"RIFF"||b.get(8..12)?!=b"WAVE" {return None}
    let mut pos=12;let mut rate=0u32;let mut channels=0u16;let mut data=None;
    while pos+8<=b.len(){let n=u32::from_le_bytes(b[pos+4..pos+8].try_into().ok()?) as usize;let start=pos+8;let end=start.checked_add(n)?;if end>b.len(){return None}
        if &b[pos..pos+4]==b"fmt "{if n<16{return None}let v=&b[start..end];if u16::from_le_bytes(v[..2].try_into().ok()?)!=1||u16::from_le_bytes(v[14..16].try_into().ok()?)!=16{return None}channels=u16::from_le_bytes(v[2..4].try_into().ok()?);rate=u32::from_le_bytes(v[4..8].try_into().ok()?);}
        if &b[pos..pos+4]==b"data"{data=Some((start,end));}pos=end+(n&1);
    }
    let (a,z)=data?;if !(1..=2).contains(&channels)||!(8000..=96000).contains(&rate)||z<=a||(z-a)%(2*channels as usize)!=0||(z-a)>rate as usize*channels as usize*2*3{return None}Some((a,z))
}
fn user_path(root:&std::path::Path, opening:bool)->std::path::PathBuf{root.join(if opening{"user-tab-open.wav"}else{"user-tab-close.wav"})}
pub fn user_ready(root:&std::path::Path,opening:bool)->bool{std::fs::read(user_path(root,opening)).ok().and_then(|b|pcm_data(&b)).is_some()}
pub fn import(root:&std::path::Path,opening:bool,source:&std::path::Path)->Result<(),String>{
    if std::fs::metadata(source).map_err(|e|e.to_string())?.len()>2_000_000{return Err("WAV должен быть меньше 2 МБ".into())}
    let b=std::fs::read(source).map_err(|e|e.to_string())?;if pcm_data(&b).is_none(){return Err("Нужен WAV PCM 16-bit, моно/стерео, до 3 секунд".into())}
    let path=user_path(root,opening);let temp=path.with_extension("tmp");std::fs::write(&temp,&b).and_then(|_|std::fs::rename(temp,path)).map_err(|e|e.to_string())
}
