import type { GraphEdge, MindMapViewState, NodeSummary } from '../types/nexus';

export interface PositionedNode {
  /** Unique visual occurrence key (`root` or `${parentInstanceId}/${node.id}`). */
  instanceId: string;
  node: NodeSummary;
  parentId: string | null;
  parentInstanceId: string | null;
  depth: number;
  x: number;
  y: number;
  width: number;
  height: number;
  side: 'center' | 'right' | 'left';
  branchColor: string;
  hasChildren: boolean;
  childCount: number;
  isCollapsed: boolean;
  /** Total appearances of `node.id` across branches in the mind map (> 1 = shared node). */
  sharedCount: number;
}

export interface PositionedEdge {
  id: string;
  fromInstanceId: string;
  toInstanceId: string;
  fromId: string;
  toId: string;
  fromX: number;
  fromY: number;
  toX: number;
  toY: number;
  side: 'right' | 'left';
  color: string;
}

export type MindMapLayoutMode = 'balanced' | 'fishbone';

export interface PositionedCrossLink {
  id: string;
  edge: GraphEdge;
  fromX: number;
  fromY: number;
  toX: number;
  toY: number;
}

export interface MindMapLayout {
  nodes: PositionedNode[];
  edges: PositionedEdge[];
  crossLinks: PositionedCrossLink[];
  /** Optional Ishikawa backbone segment when `layoutMode === 'fishbone'`. */
  spineLine?: { x1: number; y1: number; x2: number; y2: number } | null;
  /** Lookup by visual `instanceId`. */
  byInstanceId: Map<string, PositionedNode>;
  /** Lookup first visual occurrence by canonical `node.id` (for selection & navigation). */
  byId: Map<string, PositionedNode>;
  /** All visual occurrences per canonical `node.id`. */
  instancesByNodeId: Map<string, PositionedNode[]>;
  childrenMap: Map<string, string[]>;
  parentMap: Map<string, string>;
}

const BRANCH_PALETTE = [
  '#38bdf8', // sky
  '#a78bfa', // violet
  '#34d399', // emerald
  '#fbbf24', // amber
  '#fb7185', // rose
  '#22d3ee', // cyan
  '#f472b6', // pink
  '#60a5fa', // blue
];

const NODE_HEIGHT = 40;
const ROOT_HEIGHT = 52;
const H_GAP = 86;
const V_GAP = 16;

function estimateNodeWidth(title: string, isRoot: boolean, isShared: boolean): number {
  const base = isRoot ? 84 : isShared ? 82 : 58;
  const charW = isRoot ? 9.5 : 8.2;
  return Math.max(isRoot ? 156 : 112, Math.min(320, Math.round(base + title.length * charW)));
}

/**
 * Builds deterministic ordered `childrenMap` (supporting multi-parent shared nodes)
 * and a primary `parentMap` from canonical `parent_of` / `child_of` relations.
 */
export function buildTreeRelations(
  nodes: NodeSummary[],
  rootId: string,
  childOrder: Record<string, string[]>,
): { childrenMap: Map<string, string[]>; parentMap: Map<string, string> } {
  const nodeMap = new Map(nodes.map((n) => [n.id, n]));
  const rawChildren = new Map<string, Set<string>>();

  for (const node of nodes) {
    for (const rel of node.relations) {
      if (rel.type === 'parent_of' && nodeMap.has(rel.to) && rel.to !== rootId) {
        if (!rawChildren.has(node.id)) rawChildren.set(node.id, new Set());
        rawChildren.get(node.id)!.add(rel.to);
      } else if (rel.type === 'child_of' && nodeMap.has(rel.to) && node.id !== rootId) {
        if (!rawChildren.has(rel.to)) rawChildren.set(rel.to, new Set());
        rawChildren.get(rel.to)!.add(node.id);
      }
    }
  }

  const childrenMap = new Map<string, string[]>();
  const parentMap = new Map<string, string>();

  for (const node of nodes) {
    const set = rawChildren.get(node.id);
    if (!set) {
      childrenMap.set(node.id, []);
      continue;
    }

    const orderPref = childOrder[node.id] ?? [];
    const orderIdx = new Map(orderPref.map((id, idx) => [id, idx]));
    const ordered = Array.from(set).sort((a, b) => {
      const ia = orderIdx.get(a);
      const ib = orderIdx.get(b);
      if (ia !== undefined && ib !== undefined) return ia - ib;
      if (ia !== undefined) return -1;
      if (ib !== undefined) return 1;
      const na = nodeMap.get(a)?.createdAt ?? '';
      const nb = nodeMap.get(b)?.createdAt ?? '';
      return na.localeCompare(nb);
    });

    for (const cid of ordered) {
      if (!parentMap.has(cid)) {
        parentMap.set(cid, node.id);
      }
    }
    childrenMap.set(node.id, ordered);
  }

  return { childrenMap, parentMap };
}

/**
 * Computes a balanced XMind-style layout centered on `rootId`.
 *
 * Shared nodes (with multiple `parent_of` parents) render in each parent's branch
 * without duplicating canonical Markdown content, while per-path `ancestors` guards
 * prevent infinite recursion on graph cycles.
 */
export function computeMindMapLayout(
  nodes: NodeSummary[],
  viewState: MindMapViewState,
  allEdges: GraphEdge[] = [],
  layoutMode: MindMapLayoutMode = 'balanced',
): MindMapLayout {
  const nodeMap = new Map(nodes.map((n) => [n.id, n]));
  const rootId = viewState.rootId;
  const rootNode = nodeMap.get(rootId);
  const { childrenMap, parentMap } = buildTreeRelations(nodes, rootId, viewState.childOrder);

  if (!rootNode) {
    return {
      nodes: [],
      edges: [],
      crossLinks: [],
      spineLine: null,
      byInstanceId: new Map(),
      byId: new Map(),
      instancesByNodeId: new Map(),
      childrenMap,
      parentMap,
    };
  }

  const collapsedSet = new Set(viewState.collapsedIds);
  const occurrenceCounts = new Map<string, number>();

  // First pass: count reachable appearances (with cycle-safe per-path guard).
  const countReachable = (id: string, ancestors: Set<string>) => {
    occurrenceCounts.set(id, (occurrenceCounts.get(id) ?? 0) + 1);
    if (collapsedSet.has(id)) return;
    const children = childrenMap.get(id) ?? [];
    for (const cid of children) {
      if (!ancestors.has(cid)) {
        const nextAnc = new Set(ancestors);
        nextAnc.add(cid);
        countReachable(cid, nextAnc);
      }
    }
  };
  countReachable(rootId, new Set([rootId]));

  // Compute cycle-safe subtree vertical spans keyed by visual instanceId.
  const subtreeSpan = new Map<string, number>();
  const measureSpan = (id: string, instanceId: string, ancestors: Set<string>): number => {
    const children = (childrenMap.get(id) ?? []).filter((cid) => !ancestors.has(cid));
    if (children.length === 0 || collapsedSet.has(id)) {
      subtreeSpan.set(instanceId, NODE_HEIGHT);
      return NODE_HEIGHT;
    }
    let sum = 0;
    for (let i = 0; i < children.length; i++) {
      if (i > 0) sum += V_GAP;
      const cid = children[i];
      const nextAnc = new Set(ancestors);
      nextAnc.add(cid);
      sum += measureSpan(cid, `${instanceId}/${cid}`, nextAnc);
    }
    const span = Math.max(NODE_HEIGHT, sum);
    subtreeSpan.set(instanceId, span);
    return span;
  };

  const positioned: PositionedNode[] = [];
  const edges: PositionedEdge[] = [];
  const byInstanceId = new Map<string, PositionedNode>();
  const byId = new Map<string, PositionedNode>();
  const instancesByNodeId = new Map<string, PositionedNode[]>();

  const rootWidth = estimateNodeWidth(rootNode.title, true, false);
  const rootChildren = childrenMap.get(rootId) ?? [];
  const rootCollapsed = collapsedSet.has(rootId);

  if (layoutMode === 'fishbone') {
    const rootX = 280;
    const rootPos: PositionedNode = {
      instanceId: rootId,
      node: rootNode,
      parentId: null,
      parentInstanceId: null,
      depth: 0,
      x: rootX,
      y: -ROOT_HEIGHT / 2,
      width: rootWidth,
      height: ROOT_HEIGHT,
      side: 'center',
      branchColor: '#f59e0b',
      hasChildren: rootChildren.length > 0,
      childCount: rootChildren.length,
      isCollapsed: rootCollapsed,
      sharedCount: occurrenceCounts.get(rootId) ?? 1,
    };
    positioned.push(rootPos);
    byInstanceId.set(rootId, rootPos);
    byId.set(rootId, rootPos);
    instancesByNodeId.set(rootId, [rootPos]);

    let minSpineX = rootX - 240;

    if (!rootCollapsed && rootChildren.length > 0) {
      rootChildren.forEach((cid, idx) => {
        const node = nodeMap.get(cid);
        if (!node) return;
        const sharedCount = occurrenceCounts.get(cid) ?? 1;
        const width = estimateNodeWidth(node.title, false, sharedCount > 1);
        const ribIndex = Math.floor(idx / 2);
        const isTop = idx % 2 === 0;
        const spineAnchorX = rootX - 160 - ribIndex * 240;
        const branchColor =
          viewState.branchColors[cid] ?? BRANCH_PALETTE[idx % BRANCH_PALETTE.length];
        const y = isTop ? -185 : 145;
        const x = spineAnchorX - width - 35;
        minSpineX = Math.min(minSpineX, x - 60);

        const instId = `${rootId}/${cid}`;
        const subChildren = (childrenMap.get(cid) ?? []).filter(
          (g) => g !== rootId && g !== cid,
        );
        const isCollapsed = collapsedSet.has(cid);

        const pos: PositionedNode = {
          instanceId: instId,
          node,
          parentId: rootId,
          parentInstanceId: rootId,
          depth: 1,
          x,
          y,
          width,
          height: NODE_HEIGHT,
          side: 'left',
          branchColor,
          hasChildren: subChildren.length > 0,
          childCount: subChildren.length,
          isCollapsed,
          sharedCount,
        };
        positioned.push(pos);
        byInstanceId.set(instId, pos);
        if (!byId.has(cid)) byId.set(cid, pos);
        if (!instancesByNodeId.has(cid)) instancesByNodeId.set(cid, []);
        instancesByNodeId.get(cid)!.push(pos);

        // Angled Ishikawa rib connecting to horizontal spine.
        edges.push({
          id: `${rootId}->${instId}`,
          fromInstanceId: rootId,
          toInstanceId: instId,
          fromId: rootId,
          toId: cid,
          fromX: spineAnchorX,
          fromY: 0,
          toX: x + width,
          toY: y + NODE_HEIGHT / 2,
          side: 'left',
          color: branchColor,
        });

        if (!isCollapsed && subChildren.length > 0) {
          subChildren.forEach((scid, sIdx) => {
            const snode = nodeMap.get(scid);
            if (!snode) return;
            const sShared = occurrenceCounts.get(scid) ?? 1;
            const sWidth = estimateNodeWidth(snode.title, false, sShared > 1);
            const sInst = `${instId}/${scid}`;
            const sy = isTop ? y + 48 + sIdx * 46 : y - 48 - sIdx * 46;
            const sx = x - sWidth - 40;
            minSpineX = Math.min(minSpineX, sx - 40);

            const spos: PositionedNode = {
              instanceId: sInst,
              node: snode,
              parentId: cid,
              parentInstanceId: instId,
              depth: 2,
              x: sx,
              y: sy,
              width: sWidth,
              height: NODE_HEIGHT,
              side: 'left',
              branchColor,
              hasChildren: false,
              childCount: 0,
              isCollapsed: false,
              sharedCount: sShared,
            };
            positioned.push(spos);
            byInstanceId.set(sInst, spos);
            if (!byId.has(scid)) byId.set(scid, spos);
            if (!instancesByNodeId.has(scid)) instancesByNodeId.set(scid, []);
            instancesByNodeId.get(scid)!.push(spos);

            edges.push({
              id: `${instId}->${sInst}`,
              fromInstanceId: instId,
              toInstanceId: sInst,
              fromId: cid,
              toId: scid,
              fromX: x,
              fromY: y + NODE_HEIGHT / 2,
              toX: sx + sWidth,
              toY: sy + NODE_HEIGHT / 2,
              side: 'left',
              color: branchColor,
            });
          });
        }
      });
    }

    const crossLinks: PositionedCrossLink[] = [];
    for (const edge of allEdges) {
      if (edge.relType === 'parent_of' || edge.relType === 'child_of') continue;
      const src = byId.get(edge.sourceId);
      const dst = byId.get(edge.targetId);
      if (!src || !dst) continue;
      crossLinks.push({
        id: `${edge.sourceId}-${edge.relType}-${edge.targetId}`,
        edge,
        fromX: src.x + src.width / 2,
        fromY: src.y + src.height / 2,
        toX: dst.x + dst.width / 2,
        toY: dst.y + dst.height / 2,
      });
    }

    return {
      nodes: positioned,
      edges,
      crossLinks,
      spineLine: { x1: minSpineX, y1: 0, x2: rootX, y2: 0 },
      byInstanceId,
      byId,
      instancesByNodeId,
      childrenMap,
      parentMap,
    };
  }

  const rootPos: PositionedNode = {
    instanceId: rootId,
    node: rootNode,
    parentId: null,
    parentInstanceId: null,
    depth: 0,
    x: -rootWidth / 2,
    y: -ROOT_HEIGHT / 2,
    width: rootWidth,
    height: ROOT_HEIGHT,
    side: 'center',
    branchColor: '#f59e0b',
    hasChildren: rootChildren.length > 0,
    childCount: rootChildren.length,
    isCollapsed: rootCollapsed,
    sharedCount: occurrenceCounts.get(rootId) ?? 1,
  };
  positioned.push(rootPos);
  byInstanceId.set(rootId, rootPos);
  byId.set(rootId, rootPos);
  instancesByNodeId.set(rootId, [rootPos]);

  if (!rootCollapsed && rootChildren.length > 0) {
    for (const cid of rootChildren) {
      measureSpan(cid, `${rootId}/${cid}`, new Set([rootId, cid]));
    }

    const rightBranches: string[] = [];
    const leftBranches: string[] = [];
    rootChildren.forEach((cid, idx) => {
      if (idx % 2 === 0) rightBranches.push(cid);
      else leftBranches.push(cid);
    });

    const placeSubtree = (
      id: string,
      instanceId: string,
      parentPos: PositionedNode,
      depth: number,
      side: 'right' | 'left',
      topY: number,
      branchColor: string,
      ancestors: Set<string>,
    ) => {
      const node = nodeMap.get(id);
      if (!node) return;

      const sharedCount = occurrenceCounts.get(id) ?? 1;
      const span = subtreeSpan.get(instanceId) ?? NODE_HEIGHT;
      const width = estimateNodeWidth(node.title, false, sharedCount > 1);
      const centerY = topY + span / 2;
      const y = centerY - NODE_HEIGHT / 2;
      const x =
        side === 'right'
          ? parentPos.x + parentPos.width + H_GAP
          : parentPos.x - H_GAP - width;

      const children = (childrenMap.get(id) ?? []).filter((cid) => !ancestors.has(cid));
      const isCollapsed = collapsedSet.has(id);

      const pos: PositionedNode = {
        instanceId,
        node,
        parentId: parentPos.node.id,
        parentInstanceId: parentPos.instanceId,
        depth,
        x,
        y,
        width,
        height: NODE_HEIGHT,
        side,
        branchColor,
        hasChildren: children.length > 0,
        childCount: children.length,
        isCollapsed,
        sharedCount,
      };

      positioned.push(pos);
      byInstanceId.set(instanceId, pos);
      if (!byId.has(id)) byId.set(id, pos);
      if (!instancesByNodeId.has(id)) instancesByNodeId.set(id, []);
      instancesByNodeId.get(id)!.push(pos);

      const fromX = side === 'right' ? parentPos.x + parentPos.width : parentPos.x;
      const fromY = parentPos.y + parentPos.height / 2;
      const toX = side === 'right' ? x : x + width;
      const toY = y + NODE_HEIGHT / 2;

      edges.push({
        id: `${parentPos.instanceId}->${instanceId}`,
        fromInstanceId: parentPos.instanceId,
        toInstanceId: instanceId,
        fromId: parentPos.node.id,
        toId: id,
        fromX,
        fromY,
        toX,
        toY,
        side,
        color: branchColor,
      });

      if (!isCollapsed && children.length > 0) {
        let cursorY = topY;
        for (const cid of children) {
          const childInstId = `${instanceId}/${cid}`;
          const cSpan = subtreeSpan.get(childInstId) ?? NODE_HEIGHT;
          const nextAnc = new Set(ancestors);
          nextAnc.add(cid);
          placeSubtree(cid, childInstId, pos, depth + 1, side, cursorY, branchColor, nextAnc);
          cursorY += cSpan + V_GAP;
        }
      }
    };

    const layoutSide = (branchIds: string[], side: 'right' | 'left') => {
      if (branchIds.length === 0) return;
      let totalSpan = 0;
      branchIds.forEach((bid, idx) => {
        if (idx > 0) totalSpan += V_GAP * 1.5;
        totalSpan += subtreeSpan.get(`${rootId}/${bid}`) ?? NODE_HEIGHT;
      });

      let cursorY = -totalSpan / 2;
      branchIds.forEach((bid) => {
        const rootIdx = rootChildren.indexOf(bid);
        const color =
          viewState.branchColors[bid] ?? BRANCH_PALETTE[rootIdx % BRANCH_PALETTE.length];
        const instId = `${rootId}/${bid}`;
        const span = subtreeSpan.get(instId) ?? NODE_HEIGHT;
        placeSubtree(
          bid,
          instId,
          rootPos,
          1,
          side,
          cursorY,
          color,
          new Set([rootId, bid]),
        );
        cursorY += span + V_GAP * 1.5;
      });
    };

    layoutSide(rightBranches, 'right');
    layoutSide(leftBranches, 'left');
  }

  // Optional non-tree cross-links (`depends_on`, `enables`, `references`, etc.) between visible nodes.
  const crossLinks: PositionedCrossLink[] = [];
  for (const edge of allEdges) {
    if (edge.relType === 'parent_of' || edge.relType === 'child_of') continue;
    const src = byId.get(edge.sourceId);
    const dst = byId.get(edge.targetId);
    if (!src || !dst) continue;
    crossLinks.push({
      id: `${edge.sourceId}-${edge.relType}-${edge.targetId}`,
      edge,
      fromX: src.x + src.width / 2,
      fromY: src.y + src.height / 2,
      toX: dst.x + dst.width / 2,
      toY: dst.y + dst.height / 2,
    });
  }

  return {
    nodes: positioned,
    edges,
    crossLinks,
    byInstanceId,
    byId,
    instancesByNodeId,
    childrenMap,
    parentMap,
  };
}

/**
 * Resolves arrow-key navigation in the mind map using layout directionality.
 */
export function navigateMindMap(
  layout: MindMapLayout,
  currentId: string,
  direction: 'ArrowUp' | 'ArrowDown' | 'ArrowLeft' | 'ArrowRight',
): string | null {
  const curr = layout.byId.get(currentId);
  if (!curr) return null;

  const children = (layout.childrenMap.get(currentId) ?? []).filter((id) =>
    layout.byId.has(id),
  );

  if (curr.side === 'center') {
    if (direction === 'ArrowRight') {
      const rightChild = children.find((id) => layout.byId.get(id)?.side === 'right');
      return rightChild ?? children[0] ?? null;
    }
    if (direction === 'ArrowLeft') {
      const leftChild = children.find((id) => layout.byId.get(id)?.side === 'left');
      return leftChild ?? children[0] ?? null;
    }
    return null;
  }

  if (direction === 'ArrowRight') {
    if (curr.side === 'right') {
      return children[0] ?? null;
    }
    return curr.parentId;
  }

  if (direction === 'ArrowLeft') {
    if (curr.side === 'left') {
      return children[0] ?? null;
    }
    return curr.parentId;
  }

  const sameSideDepth = layout.nodes
    .filter((n) => n.side === curr.side && n.depth === curr.depth)
    .sort((a, b) => a.y - b.y);
  const idx = sameSideDepth.findIndex((n) => n.instanceId === curr.instanceId);
  if (idx === -1) return null;

  if (direction === 'ArrowUp' && idx > 0) {
    return sameSideDepth[idx - 1].node.id;
  }
  if (direction === 'ArrowDown' && idx < sameSideDepth.length - 1) {
    return sameSideDepth[idx + 1].node.id;
  }
  return null;
}
