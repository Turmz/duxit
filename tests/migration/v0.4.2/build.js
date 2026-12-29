const path = require('path');
if (!process.env.CI) return;
console.log(['a', 'b'].join(', '));
