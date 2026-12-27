/**
 * @typedef {{ id: string, name: string, type?: string, is_active?: boolean, children?: LocationNode[] }} LocationNode
 */

/**
 * Return the set of a location and all its descendants, or null when rootId is empty.
 * @param {LocationNode[]} tree
 * @param {string} rootId
 * @returns {Set<string> | null}
 */
export function descendantIds(tree, rootId) {
	if (!rootId) return null;
	/** @type {Set<string> | null} */
	let result = null;
	/** @param {LocationNode} node @param {Set<string>} acc */
	const collect = (node, acc) => {
		acc.add(node.id);
		for (const child of node.children ?? []) collect(child, acc);
	};
	/** @param {LocationNode[]} nodes */
	const find = (nodes) => {
		for (const node of nodes) {
			if (node.id === rootId) {
				const acc = new Set();
				collect(node, acc);
				result = acc;
				return true;
			}
			if (find(node.children ?? [])) return true;
		}
		return false;
	};
	find(tree);
	return result;
}
