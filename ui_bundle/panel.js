/** 飞行棋沙盒面板。把公开格位投到原图坐标，只预填宿主提供的动作及机号。 */
'use strict'

const colors = ['yellow', 'green', 'red', 'blue']
const cells = new Map()
const tokens = new Map()
const runningAnimations = new Set()
const mapSize = 630
let visualBatch
let previousPositions = new Map()

// 原图以黄方出口为基准。每组 13 个印刷格、机库和终点航道绕中心旋转四分之一圈。
function registerCell(id, x, y, turns) {
  for (let t = 0; t < turns; t++) [x, y] = [mapSize - y, x]
  const position = { x: x / mapSize * 100, y: y / mapSize * 100 }
  cells.set(id, position)
  const node = document.createElement('i')
  node.className = 'cell'
  node.dataset.anchor = 'custom:' + id
  positionAt(node, position)
  byId('cells').append(node)
}

function positionAt(node, p) {
  node.style.left = p.x + '%'
  node.style.top = p.y + '%'
}

const quarter = [
  [81, 214], [116, 198], [149, 198], [185, 212], [212, 185], [198, 149], [198, 116],
  [214, 81], [248, 66], [281, 66], [315, 56], [348, 66], [381, 66],
]
colors.forEach((color, t) => {
  quarter.forEach(([x, y], i) => registerCell('ring-' + (13 * t + i), x, y, t))
  ;[[66, 66], [132, 66], [66, 132], [132, 132]].forEach(([x, y], i) =>
    registerCell(color + '-hangar-' + (i + 1), x, y, t))
  registerCell(color + '-apron', 54, 182, t)
  ;[118, 151, 184, 217, 250, 281].forEach((x, i) => registerCell(color + '-home-' + (i + 1), x, 315, t))
})

function artwork(key, alt = '') {
  const img = document.createElement('img')
  img.src = './assets/' + key + '.webp'
  img.alt = alt
  img.draggable = false
  return img
}

function button(text, click) {
  const node = document.createElement('button')
  node.type = 'button'
  node.textContent = text
  node.addEventListener('click', click)
  return node
}

// 落点取自裁决器，原图上无需为公共格另印编号。
function bindLanding(node, destination) {
  if (!destination) return
  const marker = byId('landing')
  const show = () => {
    if (node.disabled || !offer('fly')) return
    positionAt(marker, cells.get(destination.cell))
    marker.hidden = false
  }
  const hide = () => { marker.hidden = true }
  node.addEventListener('pointerenter', show)
  node.addEventListener('focus', show)
  node.addEventListener('pointerleave', hide)
  node.addEventListener('blur', hide)
}

// 同格最多四架同色机，保持每个机号可辨；小屏另有等价的大按钮。
function drawPlanes() {
  const stacks = new Map()
  for (const f of view.public_state.fleets) {
    for (const plane of f.planes) {
      if (!stacks.has(plane.cell)) stacks.set(plane.cell, [])
      stacks.get(plane.cell).push({ f, plane })
    }
  }
  tokens.clear()
  byId('planes').replaceChildren()
  for (const [cell, stack] of stacks) {
    const center = cells.get(cell)
    if (!center) continue
    stack.forEach(({ f, plane }, i) => {
      const size = stack.length === 1 ? 5.6 : 3.65
      const dx = stack.length === 1 ? 0 : (i % 2 ? 1.45 : -1.45)
      const dy = stack.length < 3 ? 0 : (i < 2 ? -1.45 : 1.45)
      const pos = { x: center.x + dx, y: center.y + dy }
      const node = button('', () => {
        if (mayFly(f, plane.number)) submit('fly', { plane: plane.number })
      })
      node.className = 'pawn'
      node.dataset.instanceId = plane.id
      node.style.setProperty('--size', size + '%')
      positionAt(node, pos)
      node.title = f.color_name + '方 ' + plane.number + ' 号机 · ' + plane.location
      node.setAttribute('aria-label', node.title)
      bindLanding(node, plane.destination)
      const number = document.createElement('b')
      number.textContent = plane.number
      node.append(artwork(f.color), number)
      byId('planes').append(node)
      tokens.set(plane.id, { node, cell, pos, f, plane })
    })
  }
}

function refreshActions() {
  byId('landing').hidden = true
  const controls = byId('controls')
  const choices = byId('choices')
  controls.replaceChildren()
  choices.replaceChildren()
  for (const { node, f, plane } of tokens.values()) {
    const playable = Boolean(mayFly(f, plane.number))
    node.disabled = !playable
    node.classList.toggle('playable', playable)
  }
  if (offer('roll')) {
    controls.append(button('掷骰', () => submit('roll', {})))
  } else if (offer('fly')) {
    controls.textContent = '选择飞机'
    for (const { f, plane } of tokens.values()) {
      if (!mayFly(f, plane.number)) continue
      const choice = button(plane.number + ' 号机', () => submit('fly', { plane: plane.number }))
      const dest = document.createElement('small')
      dest.textContent = plane.destination.label
      bindLanding(choice, plane.destination)
      choice.setAttribute('aria-pressed', String(flightDraft.state.payload?.plane === plane.number))
      choice.append(dest)
      choices.append(choice)
    }
  } else if (flightDraft.busy) {
    controls.textContent = '行动处理中…'
  } else {
    controls.textContent = readOnly ? '只读棋盘' : view.phase === 'over' ? '对局结束' : '等待行动'
  }
}

function render() {
  const state = view.public_state
  const active = state.fleets.find(f => f.actor_id === (state.winner || view.active_speaker_id))
  byId('round').textContent = '第 ' + view.round_num + ' 轮'
  const title = view.phase === 'over' ? '获胜' : view.phase === 'roll' ? '掷骰' : '选机'
  byId('turn').textContent = active ? active.name + ' · ' + active.color_name + '方' + title : '飞行棋'
  byId('summary').textContent = state.summary
  const die = byId('die')
  if (state.die) die.replaceChildren(artwork('die_' + state.die, state.die + ' 点'))
  else die.textContent = '待掷'
  const score = byId('score')
  score.replaceChildren()
  for (const f of state.fleets) {
    const row = document.createElement('li')
    const name = document.createElement('span')
    const count = document.createElement('strong')
    name.textContent = f.color_name + ' · ' + f.name
    count.textContent = f.arrived + ' / 4'
    row.append(artwork(f.color), name, count)
    score.append(row)
  }
  drawPlanes()
  refreshActions()
}

function finishMotion() {
  for (const animation of runningAnimations) animation.cancel()
  runningAnimations.clear()
  for (const { node, pos } of tokens.values()) {
    positionAt(node, pos)
    node.classList.remove('in-flight')
  }
  byId('motion').hidden = true
}

function animate(node, frames, duration) {
  const animation = node.animate(frames, { duration, easing: 'linear' })
  runningAnimations.add(animation)
  animation.onfinish = () => runningAnimations.delete(animation)
}

const scheduler = AtpSandboxMotion.createSandboxMotionScheduler({
  root: byId('board'),
  onComplete: finishMotion,
  onGroup({ groupIndex, mode, cues, durationMs }) {
    // 权威终局已绘好。先让本批参与移动的棋子回到出发位置，再逐拍走到各自落点。
    if (groupIndex === 0) {
      const positioned = new Set()
      for (const cue of visualBatch.cues) {
        const token = tokens.get(cue.subject?.id)
        if (!token || cue.kind !== 'move' || positioned.has(token.plane.id)) continue
        const prev = previousPositions.get(token.plane.id)
        const start = prev?.cell === cue.from?.id ? prev.pos : cells.get(cue.from?.id)
        if (start) positionAt(token.node, start)
        token.node.classList.add('in-flight')
        positioned.add(token.plane.id)
      }
    }
    byId('motion').hidden = mode !== 'queue'
    byId('motion-title').textContent = cues[0]?.title || ''
    for (const cue of cues) {
      if (cue.kind === 'roll') {
        animate(byId('die'), [
          { transform: 'rotate(-15deg) scale(.8)' }, { transform: 'rotate(16deg) scale(1.08)' },
          { transform: 'rotate(-8deg)' }, { transform: 'none' },
        ], durationMs * .92)
        continue
      }
      const token = tokens.get(cue.subject?.id)
      if (!token || cue.kind !== 'move') continue
      const dest = token.cell === cue.to?.id ? token.pos : cells.get(cue.to?.id)
      if (!dest) continue
      const frames = [{ left: token.node.style.left, top: token.node.style.top }]
      const path = (cue.via || []).map(anchor => cells.get(anchor.id)).filter(Boolean)
      for (const p of [...path, dest]) frames.push({ left: p.x + '%', top: p.y + '%' })
      positionAt(token.node, dest)
      animate(token.node, frames, durationMs * .92)
    }
  },
})

byId('skip').addEventListener('click', () => scheduler.skip())
const motionPreference = window.matchMedia('(prefers-reduced-motion: reduce)')
motionPreference.addEventListener('change', () => { if (motionPreference.matches) scheduler.skip() })

const dispatch = document.querySelector('.dispatch')
const wide = window.matchMedia('(min-width: 760px)')
const tableau = document.querySelector('.tableau')
let hostHeight = window.outerHeight
let visibleLimit = Infinity

function reportHeight() {
  // iframe 的 innerHeight 是上次申请的高度。用窗口高度为宿主标题、边距和操作栏留出空间。
  const available = hostHeight > 0 ? hostHeight - 168 : 540
  const ideal = wide.matches
    ? window.innerWidth - dispatch.offsetWidth
    : window.innerWidth + dispatch.scrollHeight + 1
  const height = Math.max(260, Math.min(ideal, available, visibleLimit, 760))
  parent.postMessage({ type: 'resize', height }, '*')
}

const submit = connectFlightPanel('board', {
  refreshActions,
  beforeSubmit: () => scheduler.preempt(),
  sync(data, previous) {
    if (visualBatch && data.presentation?.batch_id === visualBatch.batch_id && previous?.phase_seq === view.phase_seq) {
      scheduler.setSpeed(data.speed)
      refreshActions()
      return
    }
    scheduler.preempt()
    previousPositions = new Map(Array.from(tokens, ([id, t]) => [id, { cell: t.cell, pos: t.pos }]))
    visualBatch = data.presentation
    render()
    if (!visualBatch) scheduler.resetHistory()
    scheduler.schedule(visualBatch, data.speed)
    reportHeight()
  },
})
const sizeObserver = new ResizeObserver(reportHeight)
sizeObserver.observe(tableau)
sizeObserver.observe(dispatch)

// 外层窗口只改变高度时，固定高度的 iframe 不会收到 resize 事件。
window.setInterval(() => {
  if (hostHeight !== window.outerHeight) {
    hostHeight = window.outerHeight
    visibleLimit = Infinity
    reportHeight()
  }
}, 300)

// 宿主工具栏占用额外空间时按实际可见高度收缩，用户向下滚动时不改变布局。
new IntersectionObserver(([entry]) => {
  const visible = entry.intersectionRect
  if (visible.top <= 1 && visible.height >= 260 && visible.height < entry.boundingClientRect.height - 1) {
    visibleLimit = Math.floor(visible.height)
    reportHeight()
  }
}, { threshold: 1 }).observe(tableau)
