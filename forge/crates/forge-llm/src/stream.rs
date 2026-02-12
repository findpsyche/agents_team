use futures::StreamExt;
use reqwest::Response;
use crate::error::LlmError;

pub struct SseStream {
    response: Response,
}

impl SseStream {
    pub fn new(response: Response) -> Self {
        Self { response }
    }

    pub async fn collect_content(self) -> Result<String, LlmError> {
        let mut content = String::new();
        let mut stream = self.response.bytes_stream();

        let mut buffer = String::new();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(LlmError::Http)?;
            buffer.push_str(&String::from_utf8_lossy(&chunk));

            while let Some(pos) = buffer.find("\n\n") {
                let event = buffer[..pos].to_string();
                buffer = buffer[pos + 2..].to_string();

                if let Some(data) = event.strip_prefix("data: ") {
                    let data = data.trim();
                    if data == "[DONE]" {
                        return Ok(content);
                    }
                    if let Ok(json) = serde_json::from_str::<serde_json::Value>(data) {
                        if let Some(delta) = json["choices"][0]["delta"]["content"].as_str() {
                            content.push_str(delta);
                        }
                    }
                }
            }
        }
        Ok(content)
    }
}
