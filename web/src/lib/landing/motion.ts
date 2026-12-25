/** Movement that starts when something comes into view. */
import type { Attachment } from 'svelte/attachments';

export const wantsCalm = () => matchMedia('(prefers-reduced-motion: reduce)').matches;

/** Calls `run` once, as soon as enough of the element can be seen. */
export function whenSeen(run: () => void, threshold = 0.25): Attachment {
	return (element) => {
		const observer = new IntersectionObserver(
			(entries) => {
				if (!entries.some(({ isIntersecting }) => isIntersecting)) return;
				observer.disconnect();
				run();
			},
			{ threshold, rootMargin: '0px 0px -8% 0px' }
		);
		observer.observe(element);
		return () => observer.disconnect();
	};
}

/** Lets an element rise into place. It is visible from the start without scripts, and
 * for people who want less motion. See `.rise` in Landing.svelte. */
export const rise: Attachment = (element) => {
	if (wantsCalm() || element.getBoundingClientRect().top < innerHeight) return;
	element.classList.add('rise');
	const stop = whenSeen(() => element.classList.add('risen'), 0.15)(element);
	return () => stop?.();
};
