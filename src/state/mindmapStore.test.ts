import { describe, expect, it } from 'vitest';
import { computeMindMapLayout, navigateMindMap } from './mindmapStore';
import type { MindMapViewState, NodeSummary } from '../types/nexus';

function makeNode(id: string, title: string, parentId?: string): NodeSummary {
  const relations = parentId
    ? [{ to: parentId, type: 'child_of', required: true }]
    : [];
  return {
    id,
    nodeType: parentId ? 'topic' : 'root',
    title,
    status: 'active',
    priority: null,
    lifeArea: null,
    tags: [],
    relations,
    body: '',
    relativePath: `${id}.md`,
    contentHash: 'hash',
    createdAt: `2026-12-15T00:00:0${id.length}Z`,
    updatedAt: `2026-12-15T00:00:0${id.length}Z`,
  };
}

describe('computeMindMapLayout & navigateMindMap', () => {
  it('lays out root and balanced left/right branches while guarding cycles', () => {
    const root = makeNode('root', 'NEXUS Root');
    const c1 = makeNode('c1', 'Branch 1', 'root');
    const c2 = makeNode('c2', 'Branch 2', 'root');
    const gc1 = makeNode('gc1', 'Leaf 1', 'c1');

    // Simulate a cycle back to root to verify cycle-safe layout pruning.
    gc1.relations.push({ to: 'root', type: 'parent_of', required: true });
    root.relations.push(
      { to: 'c1', type: 'parent_of', required: true },
      { to: 'c2', type: 'parent_of', required: true },
    );
    c1.relations.push({ to: 'gc1', type: 'parent_of', required: true });

    const viewState: MindMapViewState = {
      rootId: 'root',
      collapsedIds: [],
      childOrder: { root: ['c1', 'c2'], c1: ['gc1'] },
      branchColors: {},
      zoom: 1,
      panX: 0,
      panY: 0,
    };

    const layout = computeMindMapLayout([root, c1, c2, gc1], viewState);
    expect(layout.nodes).toHaveLength(4);
    expect(layout.edges).toHaveLength(3);
    expect(layout.byId.get('c1')?.side).toBe('right');
    expect(layout.byId.get('c2')?.side).toBe('left');
    expect(layout.byId.get('gc1')?.depth).toBe(2);

    // Keyboard navigation checks
    expect(navigateMindMap(layout, 'root', 'ArrowRight')).toBe('c1');
    expect(navigateMindMap(layout, 'root', 'ArrowLeft')).toBe('c2');
    expect(navigateMindMap(layout, 'c1', 'ArrowRight')).toBe('gc1');
    expect(navigateMindMap(layout, 'gc1', 'ArrowLeft')).toBe('c1');
    expect(navigateMindMap(layout, 'c2', 'ArrowRight')).toBe('root');
  });

  it('renders shared nodes across multiple branches with sharedCount > 1', () => {
    const root = makeNode('root', 'Root');
    const b1 = makeNode('b1', 'Career', 'root');
    const b2 = makeNode('b2', 'Finance', 'root');
    const shared = makeNode('shared', 'Emergency Fund', 'b1');

    root.relations.push(
      { to: 'b1', type: 'parent_of', required: true },
      { to: 'b2', type: 'parent_of', required: true },
    );
    b1.relations.push({ to: 'shared', type: 'parent_of', required: true });
    b2.relations.push({ to: 'shared', type: 'parent_of', required: true });

    const layout = computeMindMapLayout([root, b1, b2, shared], {
      rootId: 'root',
      collapsedIds: [],
      childOrder: { root: ['b1', 'b2'] },
      branchColors: {},
      zoom: 1,
      panX: 0,
      panY: 0,
    });

    const instances = layout.instancesByNodeId.get('shared') ?? [];
    expect(instances).toHaveLength(2);
    expect(instances[0].sharedCount).toBe(2);
    expect(instances[1].sharedCount).toBe(2);
  });

  it('prunes collapsed subtrees from visible nodes', () => {
    const root = makeNode('root', 'Root');
    const c1 = makeNode('c1', 'Branch', 'root');
    const gc1 = makeNode('gc1', 'Hidden Leaf', 'c1');
    root.relations.push({ to: 'c1', type: 'parent_of', required: true });
    c1.relations.push({ to: 'gc1', type: 'parent_of', required: true });

    const layout = computeMindMapLayout([root, c1, gc1], {
      rootId: 'root',
      collapsedIds: ['c1'],
      childOrder: {},
      branchColors: {},
      zoom: 1,
      panX: 0,
      panY: 0,
    });

    expect(layout.nodes.map((n) => n.node.id)).toEqual(['root', 'c1']);
    expect(layout.byId.get('c1')?.isCollapsed).toBe(true);
    expect(layout.byId.get('c1')?.childCount).toBe(1);
  });

  it('computes Ishikawa fishbone layout with spine and upper/lower ribs', () => {
    const root = makeNode('root', 'Problem Effect');
    const c1 = makeNode('c1', 'Process', 'root');
    const c2 = makeNode('c2', 'Tooling', 'root');
    const gc1 = makeNode('gc1', 'Missing CI', 'c1');
    root.relations.push(
      { to: 'c1', type: 'parent_of', required: true },
      { to: 'c2', type: 'parent_of', required: true },
    );
    c1.relations.push({ to: 'gc1', type: 'parent_of', required: true });

    const layout = computeMindMapLayout(
      [root, c1, c2, gc1],
      {
        rootId: 'root',
        collapsedIds: [],
        childOrder: { root: ['c1', 'c2'], c1: ['gc1'] },
        branchColors: {},
        zoom: 1,
        panX: 0,
        panY: 0,
      },
      [],
      'fishbone',
    );

    expect(layout.spineLine).toBeTruthy();
    expect(layout.byId.get('c1')!.y).toBeLessThan(0);
    expect(layout.byId.get('c2')!.y).toBeGreaterThan(0);
    expect(layout.byId.get('gc1')!.x).toBeLessThan(layout.byId.get('c1')!.x);
  });
});
