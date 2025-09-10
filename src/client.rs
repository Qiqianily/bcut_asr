use crate::models::{ASRData, ASRSegment, TaskResultResponse};
use crc32fast::Hasher;
use reqwest::Client;
use serde_json::json;
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use tracing::{info, warn};

macro_rules! api_url {
    ($suffix:expr) => {
        concat!(
            "https://member.bilibili.com/x/bcut/rubick-interface",
            $suffix
        )
    };
}
/// 申请上传
#[allow(dead_code)]
static API_REQ_UPLOAD: &str = api_url!("/resource/create");
/// 提交上传
#[allow(dead_code)]
static API_COMMIT_UPLOAD: &str = api_url!("/resource/create/complete");
/// 创建任务
#[allow(dead_code)]
static API_CREATE_TASK: &str = api_url!("/task");
/// 查询结果
#[allow(dead_code)]
static API_QUERY_RESULT: &str = api_url!("/task/result");

/// BcutASR 客户端
#[allow(dead_code)]
pub struct BcutASR {
    client: Client,
    audio_data: Vec<u8>,
    crc32_hex: String,
    use_cache: bool,
    cache_dir: String,

    // 上传相关字段
    in_boss_key: Option<String>,
    resource_id: Option<String>,
    upload_id: Option<String>,
    upload_urls: Vec<String>,
    per_size: usize,
    etags: Vec<String>,

    download_url: Option<String>,
    task_id: Option<String>,
}
#[allow(dead_code)]
impl BcutASR {
    pub fn new<P: AsRef<Path>>(audio_path: P, use_cache: bool) -> anyhow::Result<Self> {
        let path = audio_path.as_ref();
        let audio_data = fs::read(path)?;
        let crc32_hex = Self::calculate_crc32(&audio_data);
        // println!("crc32_hex = {}", crc32_hex); // 1f09fbe0 dd7e30b1
        let cache_dir = dirs_next::cache_dir()
            .map(|p| p.join("bcut_asr"))
            .unwrap_or_else(|| std::env::temp_dir().join("bcut_asr"))
            .to_string_lossy()
            .into();
        // println!("Cache dir: {}", cache_dir); // /Users/your_user_name/Library/Caches/bcut_asr
        Ok(BcutASR {
            client: Client::builder()
                .user_agent("Bilibili/1.0.0 (https://www.bilibili.com)")
                .build()?,
            audio_data,
            crc32_hex,
            use_cache,
            cache_dir,

            in_boss_key: None,
            resource_id: None,
            upload_id: None,
            upload_urls: vec![],
            per_size: 0,
            etags: vec![],

            download_url: None,
            task_id: None,
        })
    }

    pub fn new_from_bytes(audio_data: Vec<u8>, use_cache: bool) -> anyhow::Result<Self> {
        let crc32_hex = Self::calculate_crc32(&audio_data);

        let cache_dir = dirs_next::cache_dir()
            .map(|p| p.join("bcut_asr"))
            .unwrap_or_else(|| std::env::temp_dir().join("bcut_asr"))
            .to_string_lossy()
            .into();

        Ok(BcutASR {
            client: Client::builder()
                .user_agent("Bilibili/1.0.0 (https://www.bilibili.com)")
                .build()?,
            audio_data,
            crc32_hex,
            use_cache,
            cache_dir,

            in_boss_key: None,
            resource_id: None,
            upload_id: None,
            upload_urls: vec![],
            per_size: 0,
            etags: vec![],

            download_url: None,
            task_id: None,
        })
    }

    fn calculate_crc32(data: &[u8]) -> String {
        let mut hasher = Hasher::new();
        hasher.update(data);
        format!("{:08x}", hasher.finalize())
    }

    fn cache_key(&self) -> String {
        format!("BcutASR-{}", self.crc32_hex)
    }

    fn cache_file_path(&self) -> String {
        Path::new(&self.cache_dir)
            .join("asr_cache.json")
            .to_string_lossy()
            .into()
    }

    async fn load_cache(&self) -> HashMap<String, serde_json::Value> {
        if !self.use_cache {
            return HashMap::new();
        }

        let path = self.cache_file_path();
        let data = tokio::fs::read_to_string(&path).await;
        match data {
            Ok(json_str) => serde_json::from_str(&json_str).unwrap_or_default(),
            Err(_) => HashMap::new(),
        }
    }

    async fn save_cache(&self, cache: &HashMap<String, serde_json::Value>) {
        if !self.use_cache {
            return;
        }

        let path = self.cache_file_path();
        let parent = std::path::Path::new(&path).parent().unwrap();
        let _ = tokio::fs::create_dir_all(parent).await;

        let json_str = serde_json::to_string_pretty(cache).unwrap_or_default();
        let _ = tokio::fs::write(&path, json_str).await;

        // 简单清理：大于 10MB 删除
        if let Ok(metadata) = tokio::fs::metadata(&path).await {
            if metadata.len() > 10 * 1024 * 1024 {
                let _ = tokio::fs::remove_file(&path).await;
            }
        }
    }

    /// Step 1: 申请上传
    async fn request_upload(&mut self) -> anyhow::Result<()> {
        let payload = json!({
            "type": 2,
            "name": "audio.mp3",
            "size": self.audio_data.len(),
            "ResourceFileType": "mp3",
            "model_id": "8",
        });

        let resp = self
            .client
            .post(API_REQ_UPLOAD)
            .json(&payload)
            .send()
            .await?
            .error_for_status()?;
        // 申请上传时会返回一个对象
        let resp_json: serde_json::Value = resp.json().await?;
        let data = &resp_json["data"];
        // in_boss_key：biz388087788244860681/AIA583742315940563534.MP3
        self.in_boss_key = Some(data["in_boss_key"].as_str().unwrap_or("").to_string());
        // resource_id：AIA583742315940563534
        self.resource_id = Some(data["resource_id"].as_str().unwrap_or("").to_string());
        // upload_id：968cc9607fa00a3f
        self.upload_id = Some(data["upload_id"].as_str().unwrap_or("").to_string());
        // upload_urls: Array[String()]
        self.upload_urls = data["upload_urls"]
            .as_array()
            .unwrap_or(&vec![])
            .iter()
            .map(|v| v.as_str().unwrap_or("").to_string())
            .collect();
        // "per_size": Number(5242880),
        self.per_size = data["per_size"].as_u64().unwrap_or(0) as usize;

        info!(
            "申请上传成功，分片数: {}, 分片大小: {}KB",
            self.upload_urls.len(),
            self.per_size / 1024
        );

        Ok(())
    }

    /// Step 2: 分片上传
    async fn upload_parts(&mut self) -> anyhow::Result<()> {
        for (i, url) in self.upload_urls.iter().enumerate() {
            let start = i * self.per_size;
            let end = (start + self.per_size).min(self.audio_data.len());
            let chunk = &self.audio_data[start..end];

            info!(
                "正在上传分片 {}/{}: {}-{}",
                i + 1,
                self.upload_urls.len(),
                start,
                end
            );

            let resp = self
                .client
                .put(url)
                .body(chunk.to_vec())
                .header("Content-Type", "application/octet-stream")
                .send()
                .await?
                .error_for_status()?;

            if let Some(etag) = resp.headers().get("Etag") {
                self.etags.push(etag.to_str()?.to_string());
            } else {
                self.etags.push("".to_string());
            }
        }
        Ok(())
    }

    /// Step 3: 提交上传完成
    async fn commit_upload(&mut self) -> anyhow::Result<()> {
        let payload = json!({
            "InBossKey": self.in_boss_key.as_ref().unwrap(),
            "ResourceId": self.resource_id.as_ref().unwrap(),
            "Etags": self.etags.join(","),
            "UploadId": self.upload_id.as_ref().unwrap(),
            "model_id": "8",
        });

        let resp = self
            .client
            .post(API_COMMIT_UPLOAD)
            .json(&payload)
            .send()
            .await?
            .error_for_status()?;

        let resp_json: serde_json::Value = resp.json().await?;
        self.download_url = Some(
            resp_json["data"]["download_url"]
                .as_str()
                .unwrap_or("")
                .to_string(),
        );
        info!("提交上传成功");
        Ok(())
    }

    /// Step 4: 创建识别任务
    async fn create_task(&mut self) -> anyhow::Result<()> {
        let payload = json!({
            "resource": self.download_url.as_ref().unwrap(),
            "model_id": "8"
        });

        let resp = self
            .client
            .post(API_CREATE_TASK)
            .json(&payload)
            .send()
            .await?
            .error_for_status()?;

        let resp_json: serde_json::Value = resp.json().await?;
        self.task_id = Some(
            resp_json["data"]["task_id"]
                .as_str()
                .unwrap_or("")
                .to_string(),
        );
        info!("任务已创建完成: task id:{}", self.task_id.as_ref().unwrap());
        Ok(())
    }

    /// Step 5: 查询结果（轮询）
    async fn query_result(&self) -> anyhow::Result<TaskResultResponse> {
        let task_id = self
            .task_id
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("No task_id"))?;

        let resp = self
            .client
            .get(API_QUERY_RESULT)
            .query(&[
                ("model_id", "8"), // 修复：应为8，不是7
                ("task_id", task_id),
            ])
            .send()
            .await?
            .error_for_status()?;
        let resp_json: serde_json::Value = resp.json().await?;
        Ok(serde_json::from_value(resp_json["data"].clone())?)
    }

    /// 主流程：运行 ASR
    pub async fn run(&mut self) -> anyhow::Result<ASRData> {
        let cache_key = self.cache_key();
        let mut cache = self.load_cache().await;

        if self.use_cache && cache.contains_key(&cache_key) {
            warn!("缓存命中，直接返回结果");
            let cached = &cache[&cache_key];
            return self.make_segments(serde_json::from_value(cached.clone())?);
        }

        // 执行完整流程
        self.request_upload().await?;
        self.upload_parts().await?;
        self.commit_upload().await?;
        self.create_task().await?;
        info!("等待语音识别任务完成中，请稍后......");
        // 轮询结果
        let mut result = None;
        for _ in 0..500 {
            let resp = self.query_result().await?;
            if resp.state == 4 {
                result = Some(resp);
                break;
            }
            tokio::time::sleep(tokio::time::Duration::from_secs(2)).await;
        }

        let resp = result.ok_or_else(|| anyhow::anyhow!("任务超时或失败"))?;
        let raw_result: serde_json::Value = serde_json::from_str(&resp.result.unwrap_or_default())?;

        // 缓存并解析
        cache.insert(cache_key, raw_result.clone());
        self.save_cache(&cache).await;
        self.make_segments(raw_result)
    }

    /// 解析响应为标准段落
    fn make_segments(&self, resp_data: serde_json::Value) -> anyhow::Result<ASRData> {
        let temp_vec = vec![];
        let utterances = resp_data["utterances"].as_array().unwrap_or(&temp_vec);

        let segments = utterances
            .iter()
            .map(|u| ASRSegment {
                text: u["transcript"].as_str().unwrap_or("").to_string(),
                start_time: u["start_time"].as_u64().unwrap_or(0),
                end_time: u["end_time"].as_u64().unwrap_or(0),
            })
            .collect();

        Ok(ASRData::new(segments))
    }
}
