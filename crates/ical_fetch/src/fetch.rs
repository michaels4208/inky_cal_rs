use crate::Error;

/// Downloads iCal data from an `https`, `http` or `webcal` URL.
pub fn fetch(url: &str) -> Result<Vec<u8>, Error> {
    let url = url.trim();
    let bytes = match url.split_once("://") {
        // webcal is a convention for "open this in a calendar app".
        Some(("webcal" | "webcals", rest)) => http_get::get(&format!("https://{rest}")),
        _ => http_get::get(url),
    };
    bytes.map_err(Error::Download)
}
