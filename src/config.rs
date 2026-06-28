use std::env;

#[derive(Debug, Clone)]
pub struct Config {
    pub watch_dir: std::path::PathBuf,
    pub main_data_file: String,
    pub llm_base_url: String,   // OpenAI-compatible, e.g. http://192.168.1.150:8080/v1
    pub llm_model: String,      // model name to use (configurable)
    pub strategy: String,       // "timestamp" for now
}

impl Config {
    pub fn from_env_and_args(watch: std::path::PathBuf) -> Self {
        let watch_dir = watch;
        let main_data_file = env::var("SP_RECONCILER_MAIN_FILE").unwrap_or_else(|_| "data.json".to_string());
        let llm_base_url = env::var("SP_RECONCILER_LLM_BASE")
            .unwrap_or_else(|_| "http://192.168.1.150:8080/v1".to_string());
        let llm_model = env::var("SP_RECONCILER_LLM_MODEL")
            .unwrap_or_else(|_| "Qwen2.5-3B-Instruct-Q5_K_M".to_string()); // Qwen2.5-3B recommended for structured task merging
        let strategy = env::var("SP_RECONCILER_STRATEGY").unwrap_or_else(|_| "timestamp".to_string());

        Self {
            watch_dir,
            main_data_file,
            llm_base_url,
            llm_model,
            strategy,
        }
    }
}
