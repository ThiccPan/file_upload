use axum::{
    Router,
    extract::{Multipart, Path},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use mime::Mime;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::net::SocketAddr;
use std::path::Path as FsPath;
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

async fn upload_file(mut multipart: Multipart) -> impl IntoResponse {
    // Create uploads directory if it doesn't exist
    let upload_dir = "uploads";
    if !FsPath::new(upload_dir).exists() {
        if let Err(e) = fs::create_dir(upload_dir) {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed to create upload directory: {}", e),
            )
                .into_response();
        }
    }

    // Process multipart form data
    while let Some(field) = multipart.next_field().await.unwrap_or(None) {
        // Check if content type is image
        let content_type = field
            .content_type()
            .map(|ct| ct.to_string())
            .unwrap_or_default();
        if !content_type.starts_with("image/") {
            return (
                StatusCode::BAD_REQUEST,
                "Only image files are allowed".to_string(),
            )
                .into_response();
        }

        // Generate unique filename
        let filename = format!(
            "{}.{}",
            Uuid::new_v4(),
            content_type.split('/').last().unwrap_or("img")
        );
        let filepath = format!("{}/{}", upload_dir, filename);

        // Get file data
        let data = match field.bytes().await {
            Ok(data) => data,
            Err(e) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    format!("Failed to read file data: {}", e),
                )
                    .into_response();
            }
        };

        // Write file
        let mut f = match tokio::fs::File::create(&filepath).await {
            Ok(f) => f,
            Err(e) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    format!("Failed to create file: {}", e),
                )
                    .into_response();
            }
        };
        if let Err(e) = f.write_all(&data).await {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed to write file: {}", e),
            )
                .into_response();
        }
    }

    (StatusCode::OK, "File uploaded successfully".to_string()).into_response()
}

async fn list_files() -> impl IntoResponse {
    let upload_dir = "uploads";
    let mut files = Vec::new();

    if let Ok(entries) = fs::read_dir(upload_dir) {
        for entry in entries.filter_map(|e| e.ok()) {
            if let Some(filename) = entry.file_name().to_str() {
                files.push(filename.to_string());
            }
        }
    }

    axum::Json(files)
}

async fn download_file(Path(filename): Path<String>) -> impl IntoResponse {
    let filepath = format!("uploads/{}", filename);

    if !FsPath::new(&filepath).exists() {
        return (StatusCode::NOT_FOUND, "File not found".to_string()).into_response();
    }

    // Read file content
    let mut file = match File::open(&filepath) {
        Ok(f) => f,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed to open file: {}", e),
            )
                .into_response();
        }
    };

    let mut contents = Vec::new();
    if let Err(e) = file.read_to_end(&mut contents) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to read file: {}", e),
        )
            .into_response();
    }

    let parts: Vec<&str> = filepath.split('.').collect();
    let res = match parts.last() {
        Some(v) => match *v {
            "png" => mime::IMAGE_PNG,
            "jpg" => mime::IMAGE_JPEG,
            "json" => mime::APPLICATION_JSON,
            &_ => mime::TEXT_PLAIN,
        },
        None => mime::TEXT_PLAIN,
    };

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, res.to_string())
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{}\"", filename),
        )
        .body(axum::body::Body::from(contents))
        .unwrap_or_else(|_| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to build response".to_string(),
            )
                .into_response()
        })
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Create uploads directory if it doesn't exist
    let upload_dir = "uploads";
    if !FsPath::new(upload_dir).exists() {
        fs::create_dir(upload_dir)?;
    }

    // Build router
    let app = Router::new()
        .route("/upload", post(upload_file))
        .route("/files", get(list_files))
        .route("/download/:filename", get(download_file));

    let addr = SocketAddr::from(([127, 0, 0, 1], 3000));
    info!("Server running on {}", addr);
    axum_server::bind(addr)
        .handle(Handle::new())
        .serve(app.into_make_service())
        .await
        .expect("Failed to start server");

    Ok(())
}
