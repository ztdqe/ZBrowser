use base64::{engine::general_purpose::STANDARD,Engine};
use image::{ImageFormat,ImageReader,imageops::FilterType};
use std::io::Cursor;

// Keep large, non-square images out of the IPC/profile; crop in a predictable way.
pub fn normalize(data:&[u8])->Result<String,String>{
    if data.is_empty()||data.len()>8*1024*1024{return Err("Изображение слишком большое (до 8 МБ)".into())}
    let mut reader=ImageReader::new(Cursor::new(data)).with_guessed_format().map_err(|_|"Не удалось прочитать изображение")?;
    if !matches!(reader.format(),Some(ImageFormat::Png|ImageFormat::Jpeg|ImageFormat::WebP)){return Err("Поддерживаются PNG, JPEG и WebP".into())}
    let mut limits=image::Limits::default();limits.max_image_width=Some(8192);limits.max_image_height=Some(8192);limits.max_alloc=Some(96*1024*1024);reader.limits(limits);
    let img=reader.decode().map_err(|_|"Не удалось декодировать аватар")?;
    let thumb=img.resize_to_fill(256,256,FilterType::Lanczos3);
    let mut png=Cursor::new(Vec::new());thumb.write_to(&mut png,ImageFormat::Png).map_err(|_|"Ошибка обработки аватара")?;
    Ok(format!("data:image/png;base64,{}",STANDARD.encode(png.into_inner())))
}
