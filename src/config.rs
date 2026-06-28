use std::env;

#[derive(Debug, Clone)]
pub struct Config {
    pub watch_dir: std::path::PathBuf,
    pub main_data_file: String, // filename inside watch_dir that SP uses for the main state
    pub llm_base_url: String,   // OpenAI compatible, e.g. http://localhost:8080/v1
    pub strategy: String,       // "timestamp" for now
}

impl Config {
    pub fn from_env_and_args(watch: std::path::PathBuf) -> Self {
        let watch_dir = watch;
        let main_data_file = env::var("SP_RECONCILER_MAIN_FILE").unwrap_or_else(|_| "data.json".to_string());
        let llm_base_url = env::var("SP_RECONCILER_LLM_BASE")
            .unwrap_or_else(|_| "http://127.0.0.1:8080/v1".to_string());
        let strategy = env::var("SP_RECONCILER_STRATEGY").unwrap_or_else(|_| "timestamp".to_string());

        Self {
            watch_dir,
            main_data_file,
            llm_base_url,
            strategy,
        }
    }
}
