// Shared by the terrain mesh and small beach objects.
// Procedural relief fades with camera distance; finest resolved wavelength is ~4 vertex spacings.
float displacementCutoff(float cameraDistance) {
	return max(0.02, 0.0165 * cameraDistance);
}

float sandDisplacement(vec2 worldXZ, vec2 cameraXZ) {
	float cameraDistance = max(abs(worldXZ.x - cameraXZ.x), abs(worldXZ.y - cameraXZ.y));
	if (cameraDistance > 45.0) {
		return 0.0;
	}

	SandField field = sampleSandField(worldXZ);
	float relief = detailReliefScale(sandDetailAux(worldXZ));
	field.reliefScale = relief;
	field.rippleAmplitude *= relief;
	float fadeOut = 1.0 - smoothstep(25.0, 45.0, cameraDistance);

	return sandMesoHeight(field, worldXZ, displacementCutoff(cameraDistance)) * fadeOut;
}

