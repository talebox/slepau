export function polarToCartesian(azimuth, radius, center=[0,0]) {
	return [Math.cos(azimuth) * radius, -Math.sin(azimuth) * radius].map((x, i) => x + center[i])
}
export function polarToCartesianForSvg(azimuth, radius, center) {
	return polarToCartesian(azimuth, radius, center).join(" ")
}

export function gear_path(options = {}) {

	// I can probaly make due with lines and arcs
	let radius = options.radius ?? 40;
	let teeth = options.teeth ?? 18;
	let toothHeight = options.toothHeight ?? 4; // Height of a tooth, defines outer circumference
	let toothWidth = options.toothWidth ?? 6; // Width of a tooth, in inner circumference
	let center = options.center ?? [50, 50];
	let toothOffset = options.toothOffset || 0;
	let offset = 0; // Was thought as a global offset but it's not needed

	let ri = radius,
		ro = radius + toothHeight;

	let c = Math.PI * 2 * radius; // Inner circumference
	let c_teeth = teeth * toothWidth;
	let toothRWidth = (Math.PI * 2) / teeth;
	let toothRSpacing = 0;
	// console.log(c_teeth, c);
	if (c_teeth <= c) {
		toothRSpacing = (c - c_teeth) / (teeth);
		// Spacing in circumference ^
		toothRSpacing /= radius;
		toothRWidth -= toothRSpacing;
	}
	let toothRTotal = toothRWidth + toothRSpacing;
	// console.log(toothRWidth, toothRSpacing);

	/** The tooth's width at its tip, in radians. Half its width at the root is
	 * the shape every caller had before this was a knob — spelled the same way,
	 * so a caller that passes nothing gets the old path byte for byte — and a
	 * caller that draws a *meshing* tooth passes its own, narrower one, so the
	 * flank keeps its slope and the tooth keeps its centre while both its ends
	 * move in. */
	let tipRWidth = options.tipWidth;
	const [tip_a, tip_b] =
		tipRWidth === undefined
			? [toothRWidth / 4, (toothRWidth / 4) * 3]
			: [(toothRWidth - tipRWidth) / 2, (toothRWidth + tipRWidth) / 2];

	const polarToCartesianC = (a, r) => {
		return polarToCartesianForSvg(a + (toothRTotal * toothOffset) + (offset * Math.PI * 2), r, center)
	}

	let path = "M" + polarToCartesianC(0, ri);
	for (let i = 0; i < teeth; i++) {
		// The first point is the ^
		// path += `l${toothWidth/4} -${toothHeight}`;
		// path += `l${toothWidth/2} 0`;
		// path += `l${toothWidth/4} ${toothHeight}`;
		let at = (toothRWidth + toothRSpacing) * i;
		path += `L` + polarToCartesianC(at + tip_a, ro);
		path += `L` + polarToCartesianC(at + tip_b, ro);
		path += `L` + polarToCartesianC(at + toothRWidth, ri);
		path += `L` + polarToCartesianC(at + toothRWidth + toothRSpacing, ri);
	}
	path += "z";
	return path;
}