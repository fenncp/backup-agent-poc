// Downloads the chunks of one uploaded file and joins them. Used by the upload tests.
use std::path::Path;

pub async fn download_file(urls: &[&str], chunks: usize, output: &Path) {
    let client: reqwest::Client = reqwest::Client::new();
    let mut data = Vec::new();
    for i in 0..chunks {
        let response = client.get(urls[i % urls.len()]).send().await.unwrap();
        data.extend_from_slice(&response.error_for_status().unwrap().bytes().await.unwrap());
    }
    std::fs::write(output, data).unwrap();
}
