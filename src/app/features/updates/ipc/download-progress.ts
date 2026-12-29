/** How far a download is (Rust `updates::DownloadProgress`). `total` is null when the server did not say. */
export type DownloadProgress = {
  downloaded: number;
  total: number | null;
};
