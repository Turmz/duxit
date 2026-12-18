type Props = { names: string[] };
export function List({ names }: Props) {
  return <section aria-label={names.join(", ")}>
    {names.map(name => <input key={name} type={('radio' as const)} />)}
  </section>;
}
