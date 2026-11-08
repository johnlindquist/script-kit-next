// A filtered provider run is incomplete by design. Grade only the explicitly
// named primary schedule, after authenticating its owner, details and shards.
import assert from 'node:assert/strict';
import {resolve} from 'node:path';
import {readArtifactReference} from '../../devtools/design.ts';
import {readReceiptDocument,resolveReceiptDetails} from '../../devtools/lib/receipt-artifact.ts';
import {resolveSearchJourneyReceipt} from '../launcher-search-receipt.ts';

const [artifact,name,path]=process.argv.slice(2);assert.ok(artifact && name && path);
const reference=readArtifactReference(resolve(artifact)), wire=readReceiptDocument(resolve(path));
const owner=resolveReceiptDetails(wire,resolve(path));assert.deepEqual(owner.artifactReference,reference);
const journey=resolveSearchJourneyReceipt(wire,resolve(path));assert.equal(journey.cleanup.closed,true);
const executed=journey.coverage.results.filter(r=>r.executed);
assert.deepEqual(executed.map(r=>r.id),[`${name}/primary`]);
const [result]=executed;assert.equal(result.status,'passed');assert.deepEqual(result.issues,[]);
assert.ok(result.assertions.length>0 && result.assertions.every(a=>a.pass));
console.log(JSON.stringify({schedule:result.id,assertions:result.assertions.length,pass:true,scope:'named-primary-only'}));
