import { settings } from './settings.svelte';

/** Whether the browser shows notifications, and what the user wants to hear about. */
export class Notifications {
	readonly supported = 'Notification' in window;
	/** The browser refuses, and only its own settings can change that. */
	denied = $state(this.supported && Notification.permission === 'denied');

	async change(key: 'notifyReceived' | 'notifyIncluded', on: boolean): Promise<void> {
		if (on && Notification.permission !== 'granted') {
			this.denied = (await Notification.requestPermission()) !== 'granted';
			if (this.denied) return;
		}
		settings.set({ [key]: on });
	}
}
