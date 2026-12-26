// Test-only, two independent connections over pipes. No relay or network.
import assert from "node:assert/strict";
import {createInterface} from "node:readline";
const {deviceKeys, publicText, nonce, sessionKeys, pairingRoute, hostRoute} = await import(process.argv[1]);
const code = process.argv[2];
const key = await deviceKeys();
const send = frame => console.log(JSON.stringify(frame));
const lines = createInterface({input:process.stdin})[Symbol.asyncIterator]();
const read = async () => JSON.parse((await lines.next()).value);
const registration = await read();
assert.equal(registration.offer, await pairingRoute(code));
send({registered:true,offer:registration.offer});
async function open(session, route, code) {
    send({session,open:true,route});
    const computer = JSON.parse((await read()).data);
    assert.equal(registration.route,await hostRoute(computer.key));
    const phone = {key:await publicText(key.publicKey),nonce:nonce()};
    const keys = await sessionKeys({privateKey:key.privateKey,computer,phone,origin:"https://shop.example",code});
    phone.proof = await keys.seal(JSON.stringify({name:"iPhone"}));
    send({session,data:JSON.stringify(phone)});
    const next = async () => {
        const frame = await read();
        assert.equal(frame.session,session);
        return JSON.parse(await keys.open(frame.data));
    };
    if (code) {
        assert.deepEqual(await next(),{waiting:true});
        console.error(keys.pin);
        assert.equal((await read()).offer,null);
        send({registered:true,offer:null});
    }
    assert.deepEqual(await next(),{ready:true});
    return {next, post:async data => send({session,data:await keys.seal(JSON.stringify(data))})};
}
const first = await open("one",registration.offer,code);
const [init] = await first.next();
assert.equal(init.data[0].id,"a");
await first.post({op:"chat.send",id:1,chat:"a",text:"hello"});
for (const [base,fg,mark] of [["graphite","#112233ff","dark"],["paper","#fefeffff","light"]]) {
    const [theme] = await first.next();
    assert.equal(theme.ev,"desktop.theme");
    assert.equal(theme.data.base,base);
    assert.equal(theme.data.colors.fg,fg);
    assert.equal(Object.keys(theme.data.colors).length,18);
    console.error(mark);
}
const [ack] = await first.next();
assert.equal(ack.id,1);
assert(ack.ok);
await open("two",registration.route,"");
console.error("reconnected");
for (const session of ["one","two"]) assert.deepEqual(await read(),{session,close:4003});
console.error("revoked");
process.exit(0);
