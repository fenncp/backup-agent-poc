
use std::{
    fs::File,
    io::{self, Read},
    path::Path,
    sync::{atomic::AtomicUsize, Arc},
    time::Instant,
};

use crate::{
    config::Config,
    helpers::{acquire, send},
    stats::ReaderStats,
    Chunk, FileJob,
};

use thiserror::Error;

use tokio::{
    sync::{
        mpsc::{Receiver, Sender, error::SendError},
        Semaphore,
    },
    task::{JoinError, JoinSet},
};

#[derive(Debug, Error)]
pub enum ReaderError {
    #[error("File operation failed: {0}")]
    FileError(#[from] io::Error),

    #[error("Tokio Error: {0}")]
    TokioError(#[from] JoinError),

    #[error("Sender Error: {0}")]
    SenderError(#[from] SendError<Chunk>),
}

// Reads files from `files_rx` and sends their chunks to `chunks_tx`.
// Returns when `files_rx` is closed and every file has been read, which closes the chunks channel.
pub async fn read_files(
    mut files_rx: Receiver<FileJob>,
    chunks_tx: Sender<Chunk>,
    config: Arc<Config>,
    memory: Arc<Semaphore>,
    stats: Arc<ReaderStats>,
) -> Result<(), ReaderError> {
    let read_slots = Arc::new(Semaphore::new(config.reader_threads));
    let mut read_file_tasks: JoinSet<()> = JoinSet::new();

    loop {
        let Some(job) = files_rx.recv().await else { break };

        let (permit, waited) = acquire(&read_slots, 1).await;
        stats.record_waiting_reader_slot(waited);

        let chunks_tx = chunks_tx.clone();
        let config = Arc::clone(&config);
        let memory = Arc::clone(&memory);
        let stats = Arc::clone(&stats);

        read_file_tasks.spawn(async move {
            let _permit = permit;
            // A file that can't be read (e.g. permission denied) is counted, not fatal
            if let Err(e) = read_file(Arc::clone(&job.path), &config, chunks_tx, memory, Arc::clone(&stats)).await {
                stats.record_file_failed();
                println!("Read File Error: {}: {e}", job.path.display());
            }
        });
    }

    while let Some(result) = read_file_tasks.join_next().await {
        result?;
    }
    stats.timer.finish();

    Ok(())
}

async fn read_file(
    path: Arc<Path>,
    config: &Config,
    tx: Sender<Chunk>,
    memory: Arc<Semaphore>,
    stats: Arc<ReaderStats>,
) -> Result<(), ReaderError> {
    let read_chunk_size = (config.chunk_read_size_kb * 1024) as usize; // In bytes

    // The reader stage starts with its first file open (only the first call sets the time)
    stats.timer.start();
    let open_path = Arc::clone(&path);
    let (mut file, file_size, open_duration, metadata_duration) = tokio::task::spawn_blocking(move || {
        let start = Instant::now();
        let file = File::open(open_path)?;
        let open_duration = start.elapsed();
        let start = Instant::now();
        let size = file.metadata()?.len() as usize;
        Ok::<_, io::Error>((file, size, open_duration, start.elapsed()))
    })
    .await??;
    stats.record_open(open_duration);
    stats.record_metadata(metadata_duration);

    // Read only the file's size, so small files don't reserve a whole chunk or do an extra empty read
    let mut remaining = file_size;
    let file_chunks_left = Arc::new(AtomicUsize::new(file_size.div_ceil(read_chunk_size)));
    while remaining > 0 {
        let size = remaining.min(read_chunk_size);

        // Wait until there is memory for this chunk (permit is released after upload)
        let (memory_permit, waited) = acquire(&memory, size as u32).await;
        stats.record_memory_wait(waited);
        let (returned_file, buffer, read_start, read_duration) = tokio::task::spawn_blocking(move || {
            let mut buffer = vec![0u8; size];
            let read_start = Instant::now();
            // read_exact fills the whole buffer. A plain read() may return fewer bytes.
            file.read_exact(&mut buffer)?;
            Ok::<_, io::Error>((file, buffer, read_start, read_start.elapsed()))
        })
        .await??;
        file = returned_file;
        remaining -= size;
        stats.record_read(size, read_duration);

        let waited = send(&tx, Chunk { data: buffer, memory_permit, file_chunks_left: Arc::clone(&file_chunks_left), read_start }).await?;
        stats.record_channel_send_wait(waited);
    }

    stats.record_file_completed();
    Ok(())
}
