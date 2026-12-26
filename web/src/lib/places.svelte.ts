/** Cities with nodes, for the maps. Only of nodes that have agreed to be there. */
import { app } from './app.svelte';
import { t } from './i18n/index.svelte';
import map from './map.json';
import type { Place } from './net/signal';
import { settings } from './settings.svelte';

const REFRESH_MS = 60_000;
/** Time to appear on the map, or to leave it, after changing the setting. */
const CHANGE_MS = 3_000;

export type Area = 'indonesia' | 'world';

/** One or more cities that are close to each other. */
export interface Marker {
	key: string;
	x: number;
	y: number;
	/** The largest comes first and gives the name. */
	places: Place[];
	count: number;
}

export interface Places {
	/** Missing until they were loaded. */
	readonly all: Place[] | undefined;
	readonly failed: boolean;
	readonly total: number;
	/** Where most people want to look first. */
	readonly area: Area;
}

const countOf = ({ nodes }: Place) => nodes.phone + nodes.web + nodes.server;

/** Loads the places, and again every minute. */
export function loadPlaces(): Places {
	let places = $state.raw<Place[]>();
	let failed = $state(false);
	const network = $derived(app.status?.network);

	$effect(() => {
		if (!network) return;
		// Turning the setting on or off moves the user on or off the map
		void settings.stored.onMap;
		const load = async () => {
			try {
				const response = await fetch(`/api/map?network=${network}`);
				if (!response.ok) throw new Error(String(response.status));
				places = (await response.json()) as Place[];
				failed = false;
			} catch {
				failed = true;
			}
		};
		void load();
		const again = setTimeout(load, CHANGE_MS);
		const timer = setInterval(load, REFRESH_MS);
		return () => {
			clearTimeout(again);
			clearInterval(timer);
		};
	});

	return {
		get all() {
			return places;
		},
		get failed() {
			return failed;
		},
		get total() {
			return (places ?? []).reduce((sum, place) => sum + countOf(place), 0);
		},
		/** Starts with the world only if there is nothing to see in Indonesia. */
		get area() {
			const elsewhere = places?.length && !places.some(({ country }) => country === 'ID');
			return elsewhere ? 'world' : 'indonesia';
		}
	};
}

/** Closer markers than `distance`, in units of the map, are merged. */
export function markersOn(area: Area, places: Place[], distance: number): Marker[] {
	const { lon0, lat1, k, w, h } = map[area];
	const markers: Marker[] = [];
	for (const place of [...places].sort((a, b) => countOf(b) - countOf(a))) {
		const x = (place.longitude - lon0) * k;
		const y = (lat1 - place.latitude) * k;
		if (x < 0 || x > w || y < 0 || y > h) continue;
		const near = markers.find((other) => Math.hypot(other.x - x, other.y - y) < distance);
		if (near) {
			near.places.push(place);
			near.count += countOf(place);
		} else {
			const key = `${place.country}/${place.city}`;
			markers.push({ key, x, y, places: [place], count: countOf(place) });
		}
	}
	return markers;
}

export const markerName = ({ places }: Marker): string =>
	places.length > 1 ? t().map.around(places[0].city) : places[0].city;

/** How many nodes of each kind there are. */
export const kindsAt = (marker: Marker | undefined): { name: string; nodes: number }[] =>
	(['phone', 'web', 'server'] as const).map((kind) => ({
		name: t().map[kind],
		nodes: marker?.places.reduce((sum, place) => sum + place.nodes[kind], 0) ?? 0
	}));
