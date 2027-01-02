// SPDX-License-Identifier: GPL-3.0-only
// Test-only resource. The static preview never configures an issuer or a caller.
const scope = 'vault.backup.inspect';
const issuer = 'https://identity.example.invalid/realms/vault-test';
const clients = Object.freeze({'vault-android':'person','vault-web':'person'});
export const fixtureIssuer = issuer;

export function capabilityReader({createAccessTokenVerifier,keys,introspect,permitted}) {
  if (typeof introspect !== 'function' || typeof permitted !== 'function') {
    throw new TypeError('Identity and a local policy are required');
  }
  const verifier = createAccessTokenVerifier({issuer,audience:'vault-api',callers:clients,keys,introspect});
  return async (req,res) => {
    const fail = status => {
      if (status === 401) res.setHeader('WWW-Authenticate','Bearer error="invalid_token"');
      if (status === 403) res.setHeader('WWW-Authenticate','Bearer error="insufficient_scope"');
      res.writeHead(status).end();
    };
    const fields = req.headersDistinct.authorization;
    const token = fields?.length === 1 && /^Bearer ([^\s,]+)$/i.exec(fields[0])?.[1];
    if (!token || token.length > 8192) return fail(401);
    let principal;
    try {
      principal = await verifier.verifyOnline(token,scope);
    } catch (error) {
      return fail([401,403].includes(error?.status) ? error.status : 503);
    }
    try {
      if (principal.issuer !== issuer || principal.callerType !== 'person' ||
          principal.intermediary || !Object.hasOwn(clients,principal.clientId) ||
          !principal.scopes.includes(scope) ||
          permitted(principal.issuer,principal.subject,principal.clientId) !== true) return fail(403);
      if (principal.expiresAt <= Date.now()/1000) return fail(401);
    } catch {
      return fail(503);
    }
    res.writeHead(200,{'Content-Type':'application/json'});
    res.end(JSON.stringify({portableVersions:[1],maxHeaderBytes:27,upload:false,sync:false}));
  };
}
