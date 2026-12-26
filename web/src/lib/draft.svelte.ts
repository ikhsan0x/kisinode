import { constructorOf, readAbi, readCompiled } from './abi';

/** A contract that somebody is about to deploy, as they have typed it. */
export class Draft {
	code = $state('');
	/** Only needed if the code comes without an interface. */
	interfaceText = $state('');
	name = $state('');
	readonly compiled = $derived(readCompiled(this.code));
	/** Of the file, or typed separately. `null` if nobody can read it. */
	readonly abi = $derived(
		this.compiled?.abi ?? (this.interfaceText.trim() ? readAbi(this.interfaceText) : undefined)
	);
	readonly builder = $derived(constructorOf(this.abi ?? undefined));
	readonly inputs = $derived(this.builder?.inputs ?? []);
}
