import type { SavedTrack, Track } from "../types";

export function displayTitle(track: Pick<Track, "title" | "customTitle">): string {
  const custom = track.customTitle?.trim();
  return custom ? custom : track.title;
}

export function savedTrackToTrack(saved: SavedTrack): Track {
  return {
    id: saved.trackId,
    videoId: saved.videoId,
    sourceVideoId: saved.sourceVideoId,
    pageNo: saved.pageNo,
    cid: saved.cid,
    title: saved.title,
    customTitle: saved.customTitle,
    startMs: saved.startMs,
    endMs: saved.endMs,
    orderIndex: saved.orderIndex,
    strategy: saved.strategy,
  };
}
