// harness stub for `common/stores/notifications` — the toast queue, which is
// never painted by this page (no `Notifications.svelte` is mounted). The shape
// is a store so `$notifications` would work too.
const notifications = {
	add() {},
	addError() {},
	remove() {},
	clear() {},
	subscribe(run) {
		run([])
		return () => {}
	},
}
export { notifications }
export default notifications
