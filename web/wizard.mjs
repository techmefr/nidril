import { PUSHED, wizardProblem } from './facts.mjs'
import { ADDRESSLESS, CREATIONS, ENGINES, MEMORIES, creationText, fullImage } from './views.mjs'

const LAST = 3
const START = { kind: 'site', source: '', branch: 'main', name: '', database: 'no', cache: 'no', imageName: '', entry: 'web', innerPort: '80', dataPath: '', agent: '', engine: 'postgresql', memory: MEMORIES[0], access: '', address: '', unrouted: 'no' }

export function wizard({ t, element, button, dialog, agents, kind, template = null, opened = [] }) {
  const online = agents.filter((agent) => agent.online && agent.place)
  const values = { ...START, kind: CREATIONS.includes(kind) ? kind : START.kind, agent: online[0]?.agent ?? '' }
  if (template) Object.assign(values, { kind: 'image', name: template.name, imageName: template.image, innerPort: template.port, dataPath: template.data, memory: template.memory ?? MEMORIES[0] })
  let step = template ? 1 : 0
  let problem = null

  const field = (name, input, help) => {
    const label = element('label', t(name))
    input.name = name
    input.value = values[name]
    input.addEventListener('input', () => (values[name] = input.value.trim()))
    label.append(input)
    if (help) label.append(element('small', t(help), 'muted'))
    return label
  }
  const text = (name, help, placeholder = '') => {
    const input = element('input')
    input.autocomplete = 'off'
    input.placeholder = placeholder
    return field(name, input, help)
  }
  const select = (name, options) => {
    const input = element('select')
    for (const [value, label] of options) {
      const option = element('option', label)
      option.value = value
      input.append(option)
    }
    return field(name, input)
  }
  const either = [['no', t('no')], ['yes', t('yes')]]
  const isDatabase = () => values.kind === 'database'

  const isImage = () => values.kind === 'image'
  const isDockerfile = () => values.kind === 'dockerfile'
  const isCompose = () => values.kind === 'compose'
  const containerFields = () => [text('innerPort', isDockerfile() ? 'portGiven' : null), text('dataPath', 'dataPathHelp', '/data')]
  const containerLines = () => [['innerPort', values.innerPort], ['dataPath', values.dataPath || '—'], ['memory', inMemory(isImage() ? values.memory : MEMORIES[0])]]
  const inMemory = (size) => `${size} MiB`
  const isPushed = () => values.source === PUSHED
  const originField = (draw) => {
    const ways = element('div', null, 'segmented')
    ways.append(...[['fromForge', ''], ['fromPush', PUSHED]].map(([name, source]) => {
      const node = button(t(name), () => {
        if (isPushed() !== (source === PUSHED)) values.source = source
        problem = null
        draw()
      })
      node.setAttribute('aria-pressed', String(isPushed() === (source === PUSHED)))
      return node
    }))
    return ways
  }
  const sourceFields = (draw) => {
    if (isDatabase()) return [element('p', t('databaseHelp'), 'muted'), select('engine', Object.entries(ENGINES))]
    if (isImage()) return [element('p', t('imageHelp'), 'muted'), text('imageName', null, 'nginx:1.27'), ...containerFields(), select('memory', MEMORIES.map((size) => [size, inMemory(size)]))]
    const git = [originField(draw), isPushed() ? element('p', t('fromPushHelp'), 'muted') : text('source', 'sourceHelp', 'https://'), text('branch')]
    if (isCompose()) return [element('p', t('composeHelp'), 'muted'), ...git, text('entry', 'entryHelp', 'web'), text('innerPort')]
    return isDockerfile() ? [element('p', t('dockerfileHelp'), 'muted'), ...git, ...containerFields()] : git
  }
  const sourceLines = () => {
    if (isDatabase()) return [['engine', ENGINES[values.engine]]]
    if (isImage()) return [['imageName', fullImage(values.imageName)], ...containerLines()]
    const git = [['source', isPushed() ? t('fromPush') : values.source], ['branch', values.branch || 'main']]
    if (isCompose()) return [...git, ['entry', values.entry], ['innerPort', values.innerPort]]
    return isDockerfile() ? [...git, ...containerLines()] : git
  }

  const sourceStep = (draw) => {
    const kinds = element('div', null, 'source-grid')
    kinds.append(...CREATIONS.map((one) => {
      const node = button(t(one), () => {
        values.kind = one
        problem = null
        draw()
      })
      node.setAttribute('aria-pressed', String(one === values.kind))
      return node
    }))
    return [kinds, ...sourceFields(draw)]
  }
  const runtimeStep = () => [text('name', 'badName'), ...(values.kind === 'node' ? [select('database', either), select('cache', either)] : []), ...(!template && ADDRESSLESS.includes(values.kind) ? [select('unrouted', [['no', t('defaultAddress')], ['yes', t('unroutedNow')]])] : [])]
  const isUnrouted = () => values.unrouted === 'yes' && ADDRESSLESS.includes(values.kind)
  const isAsked = () => !isDatabase() && !isUnrouted() && opened.includes(values.agent)
  const isPublic = () => isAsked() && values.access === 'reach_public'
  // Nothing is chosen beforehand: who may open it is said each time.
  const accessFields = (draw) => {
    if (isDatabase() || isUnrouted() || !values.agent) return []
    if (!isAsked()) return [element('p', t('publicOff'), 'notice calm')]
    const ways = element('div', null, 'segmented')
    ways.append(...['reach_private', 'reach_public'].map((one) => {
      const node = button(t(one), () => {
        values.access = one
        problem = null
        draw()
      })
      node.setAttribute('aria-pressed', String(one === values.access))
      return node
    }))
    return [element('p', t('chooseAccess')), ways, ...(isPublic() ? [text('address', null, 'www.example.org'), element('p', t('routePublic'), 'notice')] : [])]
  }
  const hostStep = (draw) => {
    if (!online.length) return [element('p', t('noHost'), 'notice')]
    const host = select('agent', online.map((agent) => [agent.agent, `${agent.agent} · ${agent.place.project} / ${agent.place.environment}`]))
    host.addEventListener('change', draw)
    return [host, ...accessFields(draw)]
  }
  const planStep = () => {
    const place = online.find((agent) => agent.agent === values.agent)?.place
    const lines = [
      ['service', values.name],
      ['kind', t(values.kind)],
      ...sourceLines(),
      ...(values.kind === 'node' ? [['database', t(values.database)], ['cache', t(values.cache)]] : []),
      ['agent', values.agent],
      ['environment', place?.environment ?? '—'],
      ['reach', isPublic() ? `${t('reach_public')} · ${values.address}` : t(isUnrouted() ? 'unroutedNow' : 'private')],
    ]
    const list = element('dl', null, 'pairs')
    list.append(...lines.map(([label, value]) => {
      const line = element('div')
      line.append(element('dt', t(label)), element('dd', value))
      return line
    }))
    const isTemplate = template && values.kind === 'image' && fullImage(values.imageName) === template.image
    return [list, isTemplate ? element('p', t(template.access), 'notice') : null, isPublic() ? element('p', t('routeDns').replace('{address}', values.address).replace('{agent}', values.agent), 'notice') : null, element('p', t('createHelp'), 'notice calm')].filter(Boolean)
  }
  const STEPS = [['kind', sourceStep], ['runtime', runtimeStep], ['environment', hostStep], ['plan', planStep]]

  return new Promise((resolve) => {
    const finish = (answer) => {
      dialog.onclose = null
      if (dialog.open) dialog.close()
      resolve(answer)
    }
    const forward = () => {
      problem = wizardProblem(step, { ...values, isAsked: isAsked() })
      if (problem) return draw()
      if (step === LAST) return finish({ agent: values.agent, action: creationText(values), ...(isPublic() ? { route: `route ${values.name} ${values.address} public` } : {}) })
      step += 1
      return draw()
    }
    const back = () => {
      problem = null
      if (!step) return finish(null)
      step -= 1
      return draw()
    }
    function draw() {
      const [title, body] = STEPS[step]
      const form = element('form')
      const heading = element('h2', t('create'))
      heading.id = 'wizard-title'
      const progress = element('div', null, 'progress')
      progress.setAttribute('aria-hidden', 'true')
      progress.append(...STEPS.map((_, index) => element('i', null, index <= step ? 'on' : '')))
      const alert = element('p', problem ? t(problem) : '', 'problem')
      alert.setAttribute('role', 'alert')
      const next = element('button', t(step === LAST ? 'confirm' : 'next'), 'primary')
      next.type = 'submit'
      const actions = element('div', null, 'actions end')
      actions.append(button(t(step ? 'previous' : 'close'), back), next)
      form.append(heading, element('p', t('step').replace('{n}', String(step + 1)), 'muted'), progress, element('h3', t(title)), ...body(draw), alert, actions)
      form.addEventListener('submit', (event) => {
        event.preventDefault()
        forward()
      })
      dialog.replaceChildren(form)
      form.querySelector('input, select')?.focus()
    }
    dialog.onclose = () => finish(null)
    draw()
    dialog.showModal()
  })
}
