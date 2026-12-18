import { Input } from "./ui";
export const Controls = ({ kind, props }) => (
  <>
    <Input type="checkbox" />
    <ui.Input {...props} />
    <input type={kind} disabled />
    <input type="checkbox" />
  </>
);
