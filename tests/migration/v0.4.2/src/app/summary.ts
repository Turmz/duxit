export const summary = (names: string[]) => names.join(', ');
// duxit-ignore duxit/no-join-comma: log line for developers
console.log(['x', 'y'].join(', '));
