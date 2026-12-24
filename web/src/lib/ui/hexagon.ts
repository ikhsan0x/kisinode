/** Path of a hexagon that stands on a corner. */
export function hexagon(x: number, y: number, radius: number): string {
	const dx = (radius * Math.sqrt(3)) / 2;
	const half = radius / 2;
	return `M${x} ${y - radius}l${dx} ${half}v${radius}l${-dx} ${half}l${-dx} ${-half}v${-radius}z`;
}
