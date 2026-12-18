---
id: duxit/no-obsolete-html
severity: warning
message: "Replace this obsolete element with semantic HTML and CSS"
---
Obsolete presentation tags can force motion or obscure the meaning of content.
Use semantic HTML and CSS. Respect reduced motion preferences when animating.

```check
template.element: marquee, blink, center, font, big, tt, strike
```

```fail html
<marquee>News</marquee>
```

```fail html
<center>Welcome</center>
```

```pass html
<p>News</p>
```

```pass tsx
const page = <Center />;
```
