"""Objective comparison of water audio captures against a reference recording.

Usage:
	python tools/audio_compare.py timeline <file.wav>
		Per-second RMS (dBFS), spectral centroid (Hz) and spectral flatness: finds clean segments.
	python tools/audio_compare.py profile <file.wav>[@start-end] [...]
		For each file (optionally a time range in seconds): integrated RMS, 1/3-octave band levels
		relative to the total, envelope modulation (std of 50 ms RMS in dB), wave-cycle period and
		transient rate (onsets per second in the 2-8 kHz envelope).
"""

import sys

import numpy as np
from scipy.io import wavfile
from scipy.signal import butter, sosfilt

THIRD_OCTAVE_CENTRES = [31.5, 63, 125, 250, 500, 1000, 2000, 4000, 8000, 16000]


def load(spec):
	path, _, span = spec.partition("@")
	rate, data = wavfile.read(path)
	data = data.astype(np.float64)
	if data.dtype != np.float32 and np.abs(data).max() > 2.0:
		data /= 32768.0
	mono = data.mean(axis=1) if data.ndim == 2 else data
	if span:
		start, end = (float(value) for value in span.split("-"))
		mono = mono[int(start * rate):int(end * rate)]
	return rate, mono


def decibels(value):
	return 20.0 * np.log10(max(value, 1.0e-9))


def timeline(spec):
	rate, mono = load(spec)
	for second in range(len(mono) // rate):
		chunk = mono[second * rate:(second + 1) * rate]
		spectrum = np.abs(np.fft.rfft(chunk * np.hanning(len(chunk)))) + 1.0e-12
		frequencies = np.fft.rfftfreq(len(chunk), 1.0 / rate)
		centroid = (spectrum * frequencies).sum() / spectrum.sum()
		band = spectrum[(frequencies > 200) & (frequencies < 8000)]
		flatness = np.exp(np.log(band).mean()) / band.mean()
		rms = decibels(np.sqrt((chunk ** 2).mean()))
		print(f"{second:4d}s  rms {rms:6.1f}  centroid {centroid:6.0f}  flatness {flatness:.2f}")


def band_level(mono, rate, centre):
	low, high = centre / 2 ** (1 / 6), min(centre * 2 ** (1 / 6), 0.49 * rate)
	sos = butter(4, [low, high], btype="band", fs=rate, output="sos")
	return np.sqrt((sosfilt(sos, mono) ** 2).mean())


def envelope(mono, rate, window):
	size = int(window * rate)
	frames = len(mono) // size
	return np.sqrt((mono[:frames * size].reshape(frames, size) ** 2).mean(axis=1) + 1.0e-18)


def profile(spec):
	rate, mono = load(spec)
	total = np.sqrt((mono ** 2).mean())
	bands = [decibels(band_level(mono, rate, centre) / total) for centre in THIRD_OCTAVE_CENTRES]
	slow = 20.0 * np.log10(envelope(mono, rate, 0.05))
	modulation = slow.std()

	# Wave cycle: autocorrelation peak of the 0.25 s envelope between 2 and 15 s.
	cycle_envelope = envelope(mono, rate, 0.25)
	cycle_envelope = cycle_envelope - cycle_envelope.mean()
	correlation = np.correlate(cycle_envelope, cycle_envelope, "full")[len(cycle_envelope) - 1:]
	correlation /= correlation[0] + 1.0e-18
	lags = np.arange(len(correlation)) * 0.25
	valid = (lags >= 2.0) & (lags <= 15.0)
	period = lags[valid][np.argmax(correlation[valid])] if valid.any() else 0.0
	strength = correlation[valid].max() if valid.any() else 0.0

	# Transients: peaks of the 5 ms high-band envelope more than 6 dB over its 100 ms median.
	sos = butter(4, [2000, 8000], btype="band", fs=rate, output="sos")
	high = 20.0 * np.log10(envelope(sosfilt(sos, mono), rate, 0.005))
	kernel = 20
	padded = np.pad(high, kernel // 2, mode="edge")
	median = np.array([np.median(padded[index:index + kernel]) for index in range(len(high))])
	excess = high - median > 6.0
	onsets = np.count_nonzero(excess[1:] & ~excess[:-1]) / (len(mono) / rate)

	print(f"{spec}")
	print(f"  rms {decibels(total):6.1f} dBFS  modulation {modulation:4.1f} dB  cycle {period:4.1f} s (r={strength:.2f})  transients {onsets:5.1f}/s")
	print("  1/3-oct rel dB " + " ".join(f"{centre:>6g}:{level:5.1f}" for centre, level in zip(THIRD_OCTAVE_CENTRES, bands)))


if __name__ == "__main__":
	command, files = sys.argv[1], sys.argv[2:]
	for spec in files:
		(timeline if command == "timeline" else profile)(spec)
