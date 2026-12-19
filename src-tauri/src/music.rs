#[cfg(target_os = "macos")]
use chrono::Local;
use serde::{Deserialize, Serialize};
#[cfg(target_os = "macos")]
use std::process::Command;

use crate::storage::{MusicLibrarySnapshot, clear_music_library, load_music_library};
#[cfg(target_os = "macos")]
use crate::storage::{MusicPlaylistItem, MusicTrackItem, save_music_library};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MusicLibraryStatus {
    pub synced: bool,
    pub synced_at: String,
    pub favorite_count: usize,
    pub playlist_count: usize,
    pub playlist_names: Vec<String>,
}

impl MusicLibraryStatus {
    pub fn empty() -> Self {
        Self {
            synced: false,
            synced_at: String::new(),
            favorite_count: 0,
            playlist_count: 0,
            playlist_names: Vec::new(),
        }
    }

    pub fn from_snapshot(snap: &MusicLibrarySnapshot) -> Self {
        Self {
            synced: !snap.synced_at.is_empty()
                || !snap.favorites.is_empty()
                || !snap.playlists.is_empty(),
            synced_at: snap.synced_at.clone(),
            favorite_count: snap.favorites.len(),
            playlist_count: snap.playlists.len(),
            playlist_names: snap.playlists.iter().map(|p| p.name.clone()).collect(),
        }
    }
}

pub fn get_music_library_status() -> MusicLibraryStatus {
    match load_music_library() {
        Some(snap) => MusicLibraryStatus::from_snapshot(&snap),
        None => MusicLibraryStatus::empty(),
    }
}

pub fn clear_apple_music_library() -> Result<MusicLibraryStatus, String> {
    clear_music_library()?;
    Ok(MusicLibraryStatus::empty())
}

#[cfg(target_os = "macos")]
#[derive(Debug, Deserialize)]
struct RawJxaLibrary {
    #[serde(default)]
    favorites: Vec<MusicTrackItem>,
    #[serde(default)]
    playlists: Vec<MusicPlaylistItem>,
}

// 고정된 읽기 전용 JXA 스크립트: 오직 사용자가 UI에서 수동 동기화 버튼을 클릭할 때만 실행된다.
#[cfg(target_os = "macos")]
const READ_ONLY_MUSIC_JXA: &str = r#"
(() => {
  const Music = Application("Music");
  const favTracks = [];
  const seenFav = new Set();

  try {
    const lib = Music.libraryPlaylists[0];
    const matched = lib.tracks.whose({ favorited: true });
    const names = matched.name();
    const artists = matched.artist();
    const albums = matched.album();
    const limit = Math.min(names.length, 200);
    for (let i = 0; i < limit; i++) {
      const title = String(names[i] || "").trim();
      const artist = String(artists[i] || "").trim();
      const album = String(albums[i] || "").trim();
      if (!title) continue;
      const key = (artist + "||" + title).toLowerCase();
      if (!seenFav.has(key)) {
        seenFav.add(key);
        favTracks.push({ artist, title, album });
      }
    }
  } catch (e) {}

  const playlists = [];
  const seenPl = new Set();

  function collectPlaylists(plList) {
    let count = 0;
    try { count = plList.length; } catch (e) { return; }
    for (let p = 0; p < count; p++) {
      if (playlists.length >= 30) break;
      try {
        const pl = plList[p];
        let sk = "none";
        try { sk = String(pl.specialKind()); } catch (e) {}
        if (sk !== "none") continue;
        const plName = String(pl.name() || "").trim();
        if (!plName || seenPl.has(plName)) continue;
        seenPl.add(plName);

        const tNames = pl.tracks.name();
        const tArtists = pl.tracks.artist();
        const tAlbums = pl.tracks.album();
        const items = [];
        const seenTrack = new Set();
        const tLimit = Math.min(tNames.length, 80);
        for (let i = 0; i < tLimit; i++) {
          const title = String(tNames[i] || "").trim();
          const artist = String(tArtists[i] || "").trim();
          const album = String(tAlbums[i] || "").trim();
          if (!title) continue;
          const tKey = (artist + "||" + title).toLowerCase();
          if (!seenTrack.has(tKey)) {
            seenTrack.add(tKey);
            items.push({ artist, title, album });
          }
        }
        if (items.length > 0) {
          playlists.push({ name: plName, tracks: items });
        }
      } catch (e) {}
    }
  }

  try { collectPlaylists(Music.userPlaylists); } catch (e) {}
  try { collectPlaylists(Music.subscriptionPlaylists); } catch (e) {}

  return JSON.stringify({ favorites: favTracks, playlists: playlists });
})();
"#;

#[cfg(target_os = "macos")]
pub fn sync_apple_music_library() -> Result<MusicLibraryStatus, String> {
    let output = Command::new("osascript")
        .args(["-l", "JavaScript", "-e", READ_ONLY_MUSIC_JXA])
        .output()
        .map_err(|e| format!("osascript 실행에 실패했습니다: {}", e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        if stderr.contains("-1743") || stderr.to_lowercase().contains("not authorized") {
            return Err(
                "Apple Music 자동화 권한이 필요합니다. macOS [시스템 설정 → 개인정보 보호 및 보안 → 자동화]에서 d-tok의 Music 접근을 허용한 뒤 다시 눌러주세요.".to_string(),
            );
        }
        return Err(format!(
            "Apple Music 보관함을 불러오지 못했습니다: {}",
            if stderr.is_empty() {
                "알 수 없는 오류".to_string()
            } else {
                stderr
            }
        ));
    }

    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let parsed: RawJxaLibrary = serde_json::from_str(&stdout).map_err(|e| {
        format!(
            "Apple Music 데이터를 해석하지 못했습니다: {} (응답 일부: {})",
            e,
            stdout.chars().take(120).collect::<String>()
        )
    })?;

    let snapshot = MusicLibrarySnapshot {
        synced_at: Local::now().format("%Y-%m-%d %H:%M").to_string(),
        favorites: parsed.favorites,
        playlists: parsed.playlists,
    };

    save_music_library(&snapshot)?;
    Ok(MusicLibraryStatus::from_snapshot(&snapshot))
}

#[cfg(not(target_os = "macos"))]
pub fn sync_apple_music_library() -> Result<MusicLibraryStatus, String> {
    Err("Apple Music 보관함 수동 동기화는 macOS 전용 기능입니다.".to_string())
}
