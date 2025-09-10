/// 单个语音片段
#[allow(dead_code)]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ASRSegment {
    pub text: String,
    pub start_time: u64,
    pub end_time: u64,
}
#[allow(dead_code)]
impl ASRSegment {
    pub fn text2srt(&self) -> String {
        format!(
            "{} --> {}\n{}",
            millis_to_srt_time(self.start_time),
            millis_to_srt_time(self.end_time),
            self.text
        )
    }
}

/// ASR 识别结果整体
#[allow(dead_code)]
#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct ASRData {
    pub segments: Vec<ASRSegment>,
    pub text: String, // 所有文本拼接
}

impl ASRData {
    pub fn new(segments: Vec<ASRSegment>) -> Self {
        let text = segments
            .iter()
            .map(|s| s.text.as_str())
            .collect::<Vec<_>>()
            .join("，");
        Self { segments, text}
    }
}

/// 必剪接口返回的 utterance 结构
#[allow(dead_code)]
#[derive(serde::Deserialize)]
struct Utterance {
    transcript: String,
    start_time: u64,
    end_time: u64,
}

/// 必剪 API 返回的任务数据
#[allow(dead_code)]
#[derive(serde::Deserialize)]
pub struct TaskResultResponse {
    pub state: i32,             // 4 表示成功
    pub result: Option<String>, // JSON 字符串
}

/// 将毫秒转换为 SRT 时间格式: HH:MM:SS,mmm
/// 输入单位：毫秒（milliseconds）
pub fn millis_to_srt_time(millis: u64) -> String {
    let hours = millis / (3600 * 1000);
    let minutes = (millis % (3600 * 1000)) / (60 * 1000);
    let seconds = (millis % (60 * 1000)) / 1000;
    let millis = millis % 1000;

    format!("{:02}:{:02}:{:02},{:03}", hours, minutes, seconds, millis)
}