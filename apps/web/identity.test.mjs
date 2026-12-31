// SPDX-License-Identifier: GPL-3.0-only
// Run against the pinned, separately installed Identity consumer fixture.
import {test} from 'node:test';
import assert from 'node:assert/strict';
import {once} from 'node:events';
import {createHash} from 'node:crypto';
import {readFileSync} from 'node:fs';
import {resolve} from 'node:path';
import {pathToFileURL} from 'node:url';
import {createRequire} from 'node:module';
import {request} from 'node:http';
import {preview} from './server.mjs';
import {capabilityReader,fixtureIssuer} from './capabilities.mjs';

const fixture = resolve(process.env.VAULT_IDENTITY_FIXTURE);
const pin = (name,expected) => assert.equal(
  createHash('sha256').update(readFileSync(resolve(fixture,name))).digest('hex'),expected);
pin('access-token.mjs','b787b15b6e50d72fe0d035b8a0e2bef14e672795f6fc17f9627ee7a5ac60c278');
pin('package-lock.json','b70e6be0549694d776a44d79e38b652e51ffabf128c483e9197851d1c195fb7e');
const moduleURL = pathToFileURL(resolve(fixture,'access-token.mjs'));
const {createAccessTokenVerifier} = await import(moduleURL.href);
const {SignJWT,generateKeyPair,exportJWK,createLocalJWKSet} =
  await import(pathToFileURL(createRequire(moduleURL).resolve('jose')).href);
const {publicKey,privateKey} = await generateKeyPair('RS256');
const keys = createLocalJWKSet({keys:[{...await exportJWK(publicKey),kid:'test',alg:'RS256',use:'sig'}]});
const now = Math.floor(Date.now()/1000);
const base = {iss:fixtureIssuer,aud:'vault-api',sub:'sample',client_id:'vault-android',
  azp:'vault-android',scope:'vault.backup.inspect',iat:now,exp:now+240,jti:'sample-id',auth_time:now-30};
const sign = (claims,typ='at+jwt') => new SignJWT(claims)
  .setProtectedHeader({alg:'RS256',kid:'test',typ}).sign(privateKey);

test('only assigned people can read supported backup formats',async t=>{
  let calls=0;
  let live;
  const fixtureRead = capabilityReader({createAccessTokenVerifier,keys,
    introspect:async()=>{calls++; if(!live) throw new Error(); return live;},
    permitted:(iss,sub)=>iss===fixtureIssuer && sub==='sample'});
  const serve=async options=>{
    const server=preview(options).listen(0,'127.0.0.1');
    await once(server,'listening');
    t.after(()=>server.close());
    return 'http://127.0.0.1:'+server.address().port+'/api/v1/backup-capabilities';
  };
  const url=await serve({fixtureRead});
  assert.equal((await fetch(await serve())).status,404);
  const call=async (token,status) => {
    const response=await fetch(url,{headers:token ? {Authorization:'Bearer '+token} : {}});
    assert.equal(response.status,status);
    assert.equal(response.headers.get('cache-control'),'no-store');
    if(status===200) assert.deepEqual(await response.json(),
      {portableVersions:[1],maxHeaderBytes:27,upload:false,sync:false});
    else assert.equal(await response.text(),'');
  };
  await call(null,401);
  assert.equal((await fetch(url,{method:'POST'})).status,405);
  assert.equal((await fetch(url,{method:'HEAD'})).status,405);
  assert.equal((await fetch(url,{headers:{Range:'bytes=0-8'}})).status,400);
  assert.equal((await fetch(url,{headers:{Origin:'https://other.invalid'}})).status,403);
  assert.throws(()=>capabilityReader({createAccessTokenVerifier,keys,permitted:()=>true}),TypeError);
  const foreign=await generateKeyPair('RS256');
  await call(await new SignJWT(base).setProtectedHeader({alg:'RS256',kid:'test',typ:'at+jwt'})
    .sign(foreign.privateKey),401);
  const token=await sign(base);
  const req=request(url,{headers:{authorization:['Bearer '+token,'Bearer '+token]}});
  req.end();
  const [duplicate]=await once(req,'response');
  duplicate.resume();
  assert.equal(duplicate.statusCode,401);
  await call(await sign(base,'JWT'),401);
  for(const patch of [{aud:'other'},{aud:['vault-api','other']},{iss:'https://other.invalid'},
      {auth_time:undefined},{azp:'other'},{exp:now-30},{exp:now+301},{act:{}},
      {client_id:'unlisted',azp:'unlisted'}]) await call(await sign({...base,...patch}),401);
  await call(await sign({...base,scope:'vault.backup.*'}),403);
  assert.equal(calls,0);
  for(const client of ['vault-android','vault-web']) {
    const claims={...base,client_id:client,azp:client};
    live={...claims,active:true};
    await call(await sign(claims),200);
  }
  live={...base,active:true,sub:'another'};
  await call(await sign({...base,sub:'another'}),403);
  await call(token,401);
  live={...base,active:true,scope:'other'};
  await call(token,403);
  live={...base,active:true};
  await call(token,200);
  live.active=false;
  await call(token,401);
  live=null;
  await call(token,503);
  assert.equal(calls,8);
});
