import type { ClientModule } from 'claude-code'
import { drawn, indexed, moved, type Hand, type Live, type Run } from './live'

// A drawn chart in the transcript. Untouched it is the still chart. The first
// time the mouse is on it, it asks the hooks module what lies under its cells.
// It listens for no keys: a click on it would else take them from the prompt.

type Props = { width: number; lines: Run[][]; live?: Live }
type State = { hand: Hand; live?: Live; asked?: number }

const BLANK = '\u00a0'

const Chart: ClientModule<Props, State> = (props, surface) => {
  const { Box, Text } = surface.elements
  const state = surface.state ?? { hand: {} }
  // A redraw hands the lines alone; what was told of this width still holds.
  const live = props.live ?? (state.live?.width === props.width ? state.live : undefined)

  surface.onPointer(e => {
    if (e.type === 'enter' || (e.type !== 'leave' && e.button !== undefined && e.button !== 'left')) return
    const isAsking = live === undefined && state.asked !== props.width && e.type !== 'leave'
    const hand = moved(state.hand, e.type, { x: Math.floor(e.x), y: Math.floor(e.y) }, e.button === 'left')

    if (isAsking) surface.post({ width: props.width })
    surface.setState({
      hand,
      ...(live === undefined ? {} : { live }),
      ...(isAsking ? { asked: props.width } : state.asked === undefined ? {} : { asked: state.asked }),
    })
  })

  return (
    <Box flexDirection="column">
      {drawn(props.lines, props.width, live, state.hand).map(line =>
        line.length === 0 ? (
          <Text>{BLANK}</Text>
        ) : (
          <Text wrap="truncate-end">
            {line.map(run => (
              <Text color={indexed(run.fg)} backgroundColor={indexed(run.bg)} bold={run.b === true} underline={run.u === true}>
                {run.t}
              </Text>
            ))}
          </Text>
        ),
      )}
    </Box>
  )
}

export default Chart
