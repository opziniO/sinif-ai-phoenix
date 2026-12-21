let db_path = std::env::var("QUIZ_DB_PATH")
    .unwrap_or_else(|_| "/var/lib/sinif-ai-quiz/sinif_quiz.sqlite".to_string());
let static_dir = std::env::var("QUIZ_STATIC_DIR")
    .unwrap_or_else(|_| "/usr/share/sinif-ai-quiz/static".to_string());

let conn = Connection::open(&db_path).expect("SQLite açılamadı");
let serve_static = ServeDir::new(static_dir).append_index_html_on_directories(true);
