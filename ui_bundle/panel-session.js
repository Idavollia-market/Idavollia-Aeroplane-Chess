/** 飞行棋面板与宿主的消息协议。每个页面独立接收席位投影，按当前阶段提交获准动作。 */
'use strict'

const byId = id => document.getElementById(id)
let view
let readOnly = true
let pending
let sentPhase

function offer(kind) {
  if (!view || readOnly || pending || sentPhase === view.phase_seq) return undefined
  return view.allowed_actions.find(action => action.action_type === kind)
}

function mayFly(fleet, number) {
  return fleet.actor_id === view.viewer_id &&
    offer('fly')?.payload_schema?.properties?.plane?.enum?.includes(number)
}

function connectFlightPanel(panelId, { sync, refreshActions, beforeSubmit }) {
  let requestCount = 0
  window.addEventListener('message', ({ source, data }) => {
    if (source !== parent || !data) return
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
        pending = undefined
        sentPhase = undefined
        byId('error').hidden = true
      }
      sync(data, previous)
    } else if (data.type === 'action_result' && pending && pending.id === data.request_id) {
      if (data.ok) {
        sentPhase = pending.phase
      } else {
        byId('error').textContent = data.error || '动作提交失败，请重试。'
        byId('error').hidden = false
      }
      pending = undefined
      refreshActions()
    }
  })
  parent.postMessage({ type: 'ready' }, '*')

  return (kind, payload) => {
    const allowed = offer(kind)
    if (!allowed || (kind === 'fly' && !allowed.payload_schema.properties.plane.enum.includes(payload.plane))) return
    beforeSubmit?.()
    pending = { id: panelId + '-' + (++requestCount), phase: view.phase_seq }
    byId('error').hidden = true
    refreshActions()
    parent.postMessage({
      type: 'action_submit', request_id: pending.id, action_type: kind, payload,
      expected_phase_seq: view.phase_seq,
    }, '*')
  }
}
