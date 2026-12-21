const FOCUSABLE =
	'a[href], button:not([disabled]), input:not([disabled]):not([type="hidden"]), select:not([disabled]), textarea:not([disabled]), summary, [tabindex]:not([tabindex="-1"])';

/**
 * Keyboard focus of a modal dialog: moves into the dialog when it opens,
 * stays inside with Tab and returns to the opener when it closes.
 */
export function dialogFocus(node: HTMLElement) {
	const opener = document.activeElement;
	node.tabIndex = -1;
	if (!node.contains(opener)) node.focus();

	function keydown(event: KeyboardEvent) {
		if (event.key !== 'Tab') return;
		const items = [...node.querySelectorAll<HTMLElement>(FOCUSABLE)].filter(
			(el) => el.getClientRects().length > 0
		);
		const first = items[0];
		const last = items.at(-1);
		if (!first || !last) return event.preventDefault();
		const active = document.activeElement;
		if (event.shiftKey && (active === first || active === node)) {
			event.preventDefault();
			last.focus();
		} else if (!event.shiftKey && active === last) {
			event.preventDefault();
			first.focus();
		}
	}
	node.addEventListener('keydown', keydown);
	return {
		destroy() {
			node.removeEventListener('keydown', keydown);
			// Do not take the focus from something the user selected meanwhile.
			const active = document.activeElement;
			if (
				opener instanceof HTMLElement &&
				opener.isConnected &&
				(!active || active === document.body || node.contains(active))
			)
				opener.focus();
		}
	};
}
