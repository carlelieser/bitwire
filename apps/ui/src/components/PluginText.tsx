/** Plugin text in its own direction run, so it cannot reorder the app's text around it. Already cleaned by the host. */
export function PluginText(props: { text: string }) {
  return <bdi>{props.text}</bdi>;
}
