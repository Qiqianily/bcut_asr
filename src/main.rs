use bcut_asr::{LocalTimer, asr_to_file, get_file_extension, video2audio_to_mp3};
use std::path::PathBuf;
use tracing::{info, level_filters::LevelFilter, warn};
use tracing_subscriber::{Layer as _, fmt::Layer, layer::SubscriberExt, util::SubscriberInitExt};

mod client;
mod models;

use clap::Parser;
use tokio::fs;

#[derive(Parser, Debug)]
#[command(version, about, long_about = None)]
pub struct Args {
    /// 输入文件名，必须是 mp4 文件
    #[arg(short, long)]
    input: String,

    /// 输出文件名，默认为输入的文件名.srt
    #[arg(short, long)]
    output: Option<String>,

    /// 是否需要保存.txt 文件，默认为输入的文件名.txt
    #[arg(short, long, default_value = "true")]
    txt: Option<bool>,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // 初始化日志记录器,并设置日志级别为Info
    let layer = Layer::new()
        .with_timer(LocalTimer)
        .with_filter(LevelFilter::INFO);
    tracing_subscriber::registry().with(layer).init();
    // 解析输入的命令行参数
    let args: Args = Args::parse();
    info!("{:?}", args);
    let input_path = PathBuf::from(&args.input);
    // ✅ 转为绝对路径（解决“找不到文件”问题）
    let abs_input_path = fs::canonicalize(input_path.clone())
        .await
        .map_err(|e| anyhow::anyhow!("无法解析输入文件路径 {:?}: {}", input_path, e))?;
    // 检查输入文件是否存在且可读
    if !abs_input_path.exists() {
        return Err(anyhow::anyhow!("输入文件不存在: {:?}", abs_input_path));
    }
    // 检查文件的格式
    let file_extension = get_file_extension(&abs_input_path).await;
    // 根据文件格式做相应的处理
    match file_extension.as_deref() {
        Some("mp4") => {
            // ✅ 先转换成 mp3
            let result = video2audio_to_mp3(&abs_input_path).await?;
            // 转换成 PathBuf
            let input_file_mp3 = PathBuf::from(result);
            // 上传文件并进行语言识别
            asr_to_file(&input_file_mp3, true, args.txt).await?;
            // 册除转换的 mp3 文件
            let _ = fs::remove_file(input_file_mp3).await;
        }
        Some("mp3") => {
            // 直接上传，进行转换
            asr_to_file(&abs_input_path, true, args.txt).await?;
        }
        Some(unknown) => warn!("未知格式: {}", unknown),
        None => warn!("文件无扩展名，只支持 mp3/mp4 格式的文件"),
    }
    Ok(())
}
