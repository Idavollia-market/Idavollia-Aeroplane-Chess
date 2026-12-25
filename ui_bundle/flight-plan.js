/** 出动航线。读取裁决器公布的分段落点，允许当前行动席确认预览的飞机。 */
'use strict'

const select = byId('plane')
const fly = byId('fly')
let fleet

function refreshActions(state) {
  if (state?.action_type === 'fly' && fleet?.planes.some(p => p.destination && p.number === state.payload?.plane)) {
    select.value = String(state.payload.plane)
    showRoute()
    return
  }
  fly.hidden = !select.value || !mayFly(fleet, Number(select.value))
}

function showRoute() {
  for (const row of byId('compare').children) row.setAttribute('aria-pressed', String(row.value === select.value))
  const plane = fleet?.planes.find(p => p.number === Number(select.value))
  if (!plane?.destination) {
    fly.hidden = true
    return
  }
  byId('origin').textContent = plane.location + ' → ' + plane.destination.label + ' · ' + (plane.destination.returns ? '撞回 ' + plane.destination.returns + ' 架' : '无撞机')
  byId('legs').replaceChildren(...plane.destination.legs.map(leg => {
    const item = document.createElement('li')
    item.textContent = leg.maneuver + ' → ' + leg.location
    return item
  }))
  fly.textContent = '出动 ' + plane.number + ' 号机'
  refreshActions()
}

const plan = document.querySelector('.flight-plan')
const submit = connectFlightPanel('flight_plan', {
  resizeRoot: plan,
  refreshActions,
  sync(_data, previous) {
    // 同一决策点的倍速或只读状态更新不打断正在浏览的下拉框。
    if (previous?.room_id === view.room_id && previous?.phase_seq === view.phase_seq && previous?.viewer_id === view.viewer_id) {
      refreshActions()
      return
    }
    fleet = view.public_state.fleets.find(f => f.actor_id === view.active_speaker_id)
    // 宿主可能在卸载前投递下一阶段的视图，先撤去旧选项。
    const candidates = fleet?.planes.filter(p => p.destination) || []
    byId('compare').replaceChildren(...candidates.map(p => {
      const row = document.createElement('button')
      row.type = 'button'
      row.value = String(p.number)
      const route = p.destination.legs.map(leg => leg.maneuver).join(' → ')
      row.textContent = p.number + ' 号 · ' + route + ' → ' + p.destination.label + (p.destination.returns ? ' · 撞回 ' + p.destination.returns + ' 架' : '')
      row.onclick = () => { select.value = row.value; showRoute() }
      return row
    }))
    const selected = Number(select.value)
    select.replaceChildren(...candidates.map(p => new Option(fleet.color_name + '方 ' + p.number + ' 号机', p.number)))
    if (candidates.some(p => p.number === selected)) select.value = String(selected)
    if (candidates.length) showRoute()
    else {
      byId('origin').textContent = ''
      byId('legs').replaceChildren()
      fly.hidden = true
    }
  },
})

select.addEventListener('change', showRoute)
fly.addEventListener('click', () => submit('fly', { plane: Number(select.value) }))
