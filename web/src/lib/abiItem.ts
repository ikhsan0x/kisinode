import { toFunctionSelector } from 'viem';

const isParam = (param: any): boolean =>
	typeof param?.type === 'string' &&
	(param.name === undefined || typeof param.name === 'string') &&
	(!param.type.startsWith('tuple') || (Array.isArray(param.components) && param.components.every(isParam)));
const isParams = (params: any): boolean => params === undefined || (Array.isArray(params) && params.every(isParam));

/** Whether a page can work with this entry. One that is damaged would break every page that
 * meets its contract, for as long as it is stored. */
export function isItem(item: any): boolean {
	if (typeof item?.type !== 'string' || !isParams(item.inputs) || !isParams(item.outputs)) return false;
	if (!['function', 'event', 'error'].includes(item.type)) return true;
	if (typeof item.name !== 'string' || !Array.isArray(item.inputs)) return false;
	if (item.type !== 'function') return true;
	try {
		return Array.isArray(item.outputs) && toFunctionSelector(item).length === 10;
	} catch {
		return false;
	}
}
