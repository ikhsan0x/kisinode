/** Contracts that every network gets with the upgrade with services, see kips/kip-10.md.
 * Written like the node writes addresses, so they can be compared with those of the history. */
export const MULTI_SEND = 'kisi7s5X814zEANY2QViXHLhMQWaF4ZH2ed7Y';
export const KISI_VRF = 'kisi7s5X814zEANY2QViXHLhMQWaF4ZL4mRAn';
export const KISI_SCHEDULER = 'kisi7s5X814zEANY2QViXHLhMQWaF4ZVvHG4Y';
export const KISI_NAMES = 'kisi7s5X814zEANY2QViXHLhMQWaF4ZcQnrz9';

/** What they are called, instead of their addresses. */
export const SYSTEM_NAMES: Record<string, string> = {
	[MULTI_SEND]: 'MultiSend',
	[KISI_VRF]: 'KisiVrf',
	[KISI_SCHEDULER]: 'KisiScheduler',
	[KISI_NAMES]: 'KisiNames'
};
