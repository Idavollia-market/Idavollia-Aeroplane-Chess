/** 飞行棋面板与宿主的消息协议。每个页面独立接收席位投影，按布局模式上报高度并预填获准动作。 */
'use strict'

const byId = id => document.getElementById(id)
let view
let readOnly = true
let flightDraft

function offer(kind) {
  if (!view || readOnly || flightDraft.busy) return undefined
  return view.allowed_actions.find(action => action.action_type === kind)
}

function mayFly(fleet, number) {
  return fleet.actor_id === view.viewer_id &&
    offer('fly')?.payload_schema?.properties?.plane?.enum?.includes(number)
}

function connectFlightPanel(panelId, { sync, refreshActions, beforeSubmit, resizeRoot, extraObserved = [] }) {
  let heightMode = 'auto'
  let lastHeight = 0
  document.documentElement.dataset.layoutHeight = heightMode

  function reportHeight(force = false) {
    if (!resizeRoot || heightMode !== 'auto') return
    const height = Math.ceil(resizeRoot.getBoundingClientRect().height)
    if (!Number.isFinite(height) || height <= 0) return
    if (force || lastHeight === 0 || Math.abs(height - lastHeight) >= 2) {
      lastHeight = height
      parent.postMessage({ type: 'resize', height }, '*')
    }
  }

  flightDraft = window.connectDraft((state, message) => {
    byId('error').textContent = message
    byId('error').hidden = !message
    refreshActions(state)
    reportHeight()
  })
  window.addEventListener('message', ({ source, data }) => {
    if (source !== parent || !data) return
    if (data.type === 'layout_mode' && (data.height === 'auto' || data.height === 'allocated')) {
      heightMode = data.height
      document.documentElement.dataset.layoutHeight = heightMode
      if (heightMode === 'auto') {
        lastHeight = 0
        reportHeight(true)
        requestAnimationFrame(() => reportHeight(true))
      }
      return
    }
    if (data.type === 'view_sync' && data.view?.public_state?.fleets) {
      const previous = view
      view = data.view
      // 牌桌演出键和位置文案由同一格位推导，规则投影只保留机号与进度。
      for (const fleet of view.public_state.fleets) {
        for (const plane of fleet.planes) {
          plane.id = fleet.color + '-' + plane.number
          const home = fleet.color_name + '方'
          const p = plane.progress
          plane.location = p < 0 ? home + '机库' : p === 0 ? home + '起飞坪'
            : p <= 50 ? '公共航线 ' + (Number(plane.cell.slice(5)) + 1) + ' 格'
            : p === 56 ? home + '终点' : home + '航道第 ' + (p - 50) + ' 格'
        }
      }
      readOnly = data.read_only === true
      if (previous?.phase_seq !== view.phase_seq || previous?.viewer_id !== view.viewer_id) {
        byId('error').hidden = true
      }
      sync(data, previous)
      reportHeight()
    }
  })

  if (resizeRoot && typeof ResizeObserver === 'function') {
    const observer = new ResizeObserver(() => reportHeight())
    observer.observe(resizeRoot)
    for (const el of extraObserved) {
      if (el) observer.observe(el)
    }
  }
  window.addEventListener('resize', () => reportHeight())
  parent.postMessage({ type: 'ready' }, '*')
  requestAnimationFrame(() => reportHeight())

  return (kind, payload) => {
    const allowed = offer(kind)
    if (!allowed || (kind === 'fly' && !allowed.payload_schema.properties.plane.enum.includes(payload.plane))) return
    beforeSubmit?.()
    flightDraft.update(kind, payload)
  }
}
