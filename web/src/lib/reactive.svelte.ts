/**
 * Makes `value` deeply reactive, for form copies held in a
 * `$derived`: they start over when what they derive from changes, and their
 * fields can still be edited one by one.
 */
export function deep<T>(value: T): T {
	const state = $state(value);
	return state;
}
