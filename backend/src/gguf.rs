use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

const MAX_METADATA_KEY_BYTES: u64 = 1024 * 1024;

pub fn context_length(path: &Path) -> Result<Option<u64>, String> {
    let mut file = File::open(path).map_err(|error| error.to_string())?;
    let mut magic = [0_u8; 4];
    file.read_exact(&mut magic)
        .map_err(|error| error.to_string())?;
    if &magic != b"GGUF" {
        return Err("invalid GGUF magic".to_owned());
    }
    let version = read_u32(&mut file)?;
    if !(2..=3).contains(&version) {
        return Err(format!("unsupported GGUF version: {version}"));
    }
    let _tensor_count = read_u64(&mut file)?;
    let metadata_count = read_u64(&mut file)?;

    for _ in 0..metadata_count {
        let key = read_string(&mut file)?;
        let value_type = read_u32(&mut file)?;
        if key.ends_with(".context_length") {
            return read_integer(&mut file, value_type);
        }
        skip_value(&mut file, value_type)?;
    }
    Ok(None)
}

fn read_integer(file: &mut File, value_type: u32) -> Result<Option<u64>, String> {
    match value_type {
        0 => Ok(Some(read_u8(file)?.into())),
        1 => Ok(u64::try_from(read_i8(file)?).ok()),
        2 => Ok(Some(read_u16(file)?.into())),
        3 => Ok(u64::try_from(read_i16(file)?).ok()),
        4 => Ok(Some(read_u32(file)?.into())),
        5 => Ok(u64::try_from(read_i32(file)?).ok()),
        10 => Ok(Some(read_u64(file)?)),
        11 => Ok(u64::try_from(read_i64(file)?).ok()),
        _ => {
            skip_value(file, value_type)?;
            Ok(None)
        }
    }
}

fn skip_value(file: &mut File, value_type: u32) -> Result<(), String> {
    let fixed_size = match value_type {
        0 | 1 | 7 => Some(1_u64),
        2 | 3 => Some(2),
        4..=6 => Some(4),
        10..=12 => Some(8),
        _ => None,
    };
    if let Some(size) = fixed_size {
        return seek_forward(file, size);
    }
    match value_type {
        8 => {
            let length = read_u64(file)?;
            seek_forward(file, length)
        }
        9 => {
            let element_type = read_u32(file)?;
            let length = read_u64(file)?;
            if element_type == 8 {
                for _ in 0..length {
                    let string_length = read_u64(file)?;
                    seek_forward(file, string_length)?;
                }
                return Ok(());
            }
            let element_size = match element_type {
                0 | 1 | 7 => 1_u64,
                2 | 3 => 2,
                4..=6 => 4,
                10..=12 => 8,
                _ => return Err(format!("unsupported GGUF array type: {element_type}")),
            };
            seek_forward(
                file,
                element_size
                    .checked_mul(length)
                    .ok_or("GGUF array length overflow")?,
            )
        }
        _ => Err(format!("unsupported GGUF metadata type: {value_type}")),
    }
}

fn read_string(file: &mut File) -> Result<String, String> {
    let length = read_u64(file)?;
    if length > MAX_METADATA_KEY_BYTES {
        return Err("GGUF metadata key is too large".to_owned());
    }
    let mut bytes = vec![0; usize::try_from(length).map_err(|error| error.to_string())?];
    file.read_exact(&mut bytes)
        .map_err(|error| error.to_string())?;
    String::from_utf8(bytes).map_err(|error| error.to_string())
}

fn seek_forward(file: &mut File, bytes: u64) -> Result<(), String> {
    let offset = i64::try_from(bytes).map_err(|error| error.to_string())?;
    file.seek(SeekFrom::Current(offset))
        .map(|_| ())
        .map_err(|error| error.to_string())
}

macro_rules! read_number {
    ($name:ident, $type:ty) => {
        fn $name(file: &mut File) -> Result<$type, String> {
            let mut bytes = [0_u8; std::mem::size_of::<$type>()];
            file.read_exact(&mut bytes)
                .map_err(|error| error.to_string())?;
            Ok(<$type>::from_le_bytes(bytes))
        }
    };
}

read_number!(read_u8, u8);
read_number!(read_i8, i8);
read_number!(read_u16, u16);
read_number!(read_i16, i16);
read_number!(read_u32, u32);
read_number!(read_i32, i32);
read_number!(read_u64, u64);
read_number!(read_i64, i64);

#[cfg(test)]
mod tests {
    use std::{fs::File, io::Write};

    use super::context_length;

    fn write_string(file: &mut File, value: &str) {
        file.write_all(&(value.len() as u64).to_le_bytes())
            .expect("string length");
        file.write_all(value.as_bytes()).expect("string");
    }

    #[test]
    fn reads_context_length_after_other_metadata() {
        let path = std::env::temp_dir().join(format!("rust-chat-gguf-{}.gguf", std::process::id()));
        let mut file = File::create(&path).expect("file");
        file.write_all(b"GGUF").expect("magic");
        file.write_all(&3_u32.to_le_bytes()).expect("version");
        file.write_all(&0_u64.to_le_bytes()).expect("tensor count");
        file.write_all(&2_u64.to_le_bytes())
            .expect("metadata count");
        write_string(&mut file, "general.name");
        file.write_all(&8_u32.to_le_bytes()).expect("string type");
        write_string(&mut file, "test");
        write_string(&mut file, "gemma4.context_length");
        file.write_all(&4_u32.to_le_bytes()).expect("u32 type");
        file.write_all(&131_072_u32.to_le_bytes()).expect("context");
        drop(file);

        assert_eq!(context_length(&path).expect("context"), Some(131_072));
        std::fs::remove_file(path).expect("cleanup");
    }
}
