/** What the frame of the desktop website shows about the page inside of it. */
class Shell {
	title = $state('');
	/** Where the arrow next to the title leads. */
	back = $state<string>();
	/** Whether the search is open. */
	searching = $state(false);
}

export const shell = new Shell();
