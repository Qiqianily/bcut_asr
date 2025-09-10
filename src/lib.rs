pub mod client;
pub mod models;

pub use client::BcutASR;
pub use models::{ASRData, ASRSegment};
use std::path::Path;
use tokio::fs;
use tokio::process::Command;
use tracing::info;
use tracing_subscriber::fmt::format::Writer;
use tracing_subscriber::fmt::time::FormatTime;

// 自定义时间格式
pub struct LocalTimer;
// 东八区
const fn east8() -> Option<chrono::FixedOffset> {
    chrono::FixedOffset::east_opt(8 * 3600)
}
// 实现 FormatTime  trait 来自定义时间格式
impl FormatTime for LocalTimer {
    fn format_time(&self, w: &mut Writer<'_>) -> std::fmt::Result {
        let now = chrono::Utc::now().with_timezone(&east8().unwrap());
        write!(w, "{}", now.format("%FT%T%.3f"))
    }
}

/// 将视频文件转为同目录下的 .mp3 音频文件（使用绝对路径，避免找不到文件）
pub async fn video2audio_to_mp3<P: AsRef<Path>>(input: &P) -> anyhow::Result<String> {
    // 获取文件的绝对路径
    let abs_input_path = input.as_ref();
    // 🐂 生成输出路径：同目录，同文件名，扩展名改为 .mp3
    let output_path = abs_input_path.with_extension("mp3");
    // 输出的文件路径
    let output_str = output_path
        .to_str()
        .ok_or_else(|| anyhow::anyhow!("输出路径包含非法字符: {:?}", output_path))?;
    // info!("输出音频路径: {}", output_str);

    // ✅ 创建输出目录
    if let Some(parent) = output_path.parent() {
        fs::create_dir_all(parent)
            .await
            .map_err(|e| anyhow::anyhow!("无法创建输出目录 {:?}: {}", parent, e))?;
    }
    info!("开始转换为音频文件，请稍等...");
    // 🚀 调用 ffmpeg，捕获输出
    let output_result = Command::new("ffmpeg")
        .arg("-i")
        .arg(&abs_input_path)
        .arg("-ac")
        .arg("1")
        .arg("-f")
        .arg("mp3")
        .arg("-af")
        .arg("aresample=async=1")
        .arg("-y")
        .arg(&output_path)
        .output() // 同时获取 stdout/stderr/status
        .await;

    let output = match output_result {
        Ok(output) => output,
        Err(e) => {
            return Err(anyhow::anyhow!("无法运行 ffmpeg，请确保已安装: {}", e));
        }
    };

    // ✅ 检查是否成功
    if output.status.success() {
        Ok(output_str.to_string())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(anyhow::anyhow!("ffmpeg 转换失败:\n{}", stderr))
    }
}

/// 获取输入文件的类型。
pub async fn get_file_extension<P: AsRef<Path>>(input: &P) -> Option<String> {
    input
        .as_ref() // &P -> &Path
        .extension() // 返回 Option<OsStr>
        .and_then(|ext| ext.to_str()) // Option<&str> 转为 &str
        .map(|s| s.to_lowercase()) // 统一转小写
}

pub async fn asr_to_file<P: AsRef<Path>>(input_file_mp3: &P, is_cache: bool,save_txt:Option<bool>) -> anyhow::Result<()> {
    let input_file_mp3 = input_file_mp3.as_ref();
    // ⬆️ 再把 mp3 上传
    let mut asr = BcutASR::new(input_file_mp3, is_cache)?;
    // 🈴 拿到转换的结果
    let result = asr.run().await?;
    // 1. 生成 .txt 路径
    let txt_path = input_file_mp3.with_extension("txt");
    if save_txt == Some(true) {
        // 写入 txt 文件中
        fs::write(txt_path, result.text).await?;
    }

    // 2. 生成 .srt 路径
    let srt_path = input_file_mp3.with_extension("srt");
    let mut srt_str = vec![];
    for (index, seg) in result.segments.iter().enumerate() {
        // index: usize, 当前元素的索引（从 0 开始）
        // seg: &Segment, 当前元素的引用
        let srt_content = format!("{}\n{}\n", index+1, seg.text2srt());
        srt_str.push(srt_content);
    }
    fs::write(srt_path, srt_str.join("\n")).await?;
    info!("成功! 文件 {} 转换完成！", input_file_mp3.display());
    Ok(())
}
