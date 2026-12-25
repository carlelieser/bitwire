/** Text a plugin supplies, in a direction run of its own whatever script it is in, so it cannot reorder what the app wrote around it (PLUGINS §7.5). The host has cleaned it already; copying it gives that text and no mark of the app's. */
export function PluginText(props: { text: string }) {
  return <bdi>{props.text}</bdi>;
}
