// A silent WAV the webview can really decode, so the fixture "plays" through the app's own
// audio path. Shared by Node (the desktop asset route) and the page (read_file_bytes on Android).

/** Sample rate of the fixture audio: 8 kHz, 8-bit mono keeps a 4-minute track under 2 MB. */
export const WAV_RATE = 8000;

/** A silent 8-bit mono PCM WAV of `seconds`, as bytes. */
export function silentWav(seconds) {
  const samples = Math.max(1, Math.floor(seconds * WAV_RATE));
  const bytes = new Uint8Array(44 + samples);
  const view = new DataView(bytes.buffer);
  const ascii = (offset, s) => {
    for (let i = 0; i < s.length; i++) view.setUint8(offset + i, s.charCodeAt(i));
  };
  ascii(0, "RIFF");
  view.setUint32(4, 36 + samples, true);
  ascii(8, "WAVE");
  ascii(12, "fmt ");
  view.setUint32(16, 16, true); // fmt chunk size
  view.setUint16(20, 1, true); // PCM
  view.setUint16(22, 1, true); // mono
  view.setUint32(24, WAV_RATE, true);
  view.setUint32(28, WAV_RATE, true); // byte rate
  view.setUint16(32, 1, true); // block align
  view.setUint16(34, 8, true); // bits per sample
  ascii(36, "data");
  view.setUint32(40, samples, true);
  bytes.fill(128, 44); // unsigned 8-bit PCM: 128 is silence
  return bytes;
}

/**
 * A 16-bit mono WAV of these tones together, each at a tenth of full scale (-20 dB). Whole in itself
 * (no name from outside), so that a test can also run it in the page.
 */
export function toneWav(seconds, tones) {
  const rate = 44100;
  const samples = seconds * rate;
  const bytes = new Uint8Array(44 + samples * 2);
  const view = new DataView(bytes.buffer);
  const ascii = (offset, s) => [...s].forEach((c, i) => view.setUint8(offset + i, c.charCodeAt(0)));
  ascii(0, "RIFF");
  view.setUint32(4, 36 + samples * 2, true);
  ascii(8, "WAVEfmt ");
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true); // PCM
  view.setUint16(22, 1, true); // mono
  view.setUint32(24, rate, true);
  view.setUint32(28, rate * 2, true);
  view.setUint16(32, 2, true);
  view.setUint16(34, 16, true);
  ascii(36, "data");
  view.setUint32(40, samples * 2, true);
  for (let i = 0; i < samples; i++) {
    let v = 0;
    for (const hz of tones) v += 0.1 * Math.sin((2 * Math.PI * hz * i) / rate);
    view.setInt16(44 + i * 2, Math.round(v * 32767), true);
  }
  return bytes;
}
