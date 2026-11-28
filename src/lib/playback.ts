/** 播放倍速档位；1 为默认基准。 */
export const PLAYBACK_RATES = [0.5, 1, 1.25, 1.5, 2, 2.5, 3] as const;

export type PlaybackRate = (typeof PLAYBACK_RATES)[number];

export function isPlaybackRate(value: number): value is PlaybackRate {
  return (PLAYBACK_RATES as readonly number[]).includes(value);
}
