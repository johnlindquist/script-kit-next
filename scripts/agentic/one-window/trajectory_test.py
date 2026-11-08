"""Regression controls for temporal acceptance; no app or desktop access."""
import copy
import importlib.util
import unittest
from pathlib import Path
from trajectory import content_anchor, frame_owner, reversals, validated_histories

spec = importlib.util.spec_from_file_location('stress_report', Path(__file__).with_name('stress-report.py'))
stress = importlib.util.module_from_spec(spec); spec.loader.exec_module(stress)


def fixture():
    steps, runs = [], []
    for ri, labels in enumerate((['Wait','Ask'], ['First','Second','Wait'])):
        history, captured = [], []
        for i, label in enumerate(labels):
            pixel = ri == 0 or i == 2; name = 'w' + str(i); text = 'x' * (i + 1)
            f = dict(pid=10 + ri, sessionGeneration=str(ri), processInstanceId='p'+str(ri), binarySha256='bin', manifestSha256='manifest',
                     target=dict(windowId='main', windowGeneration=1, frameGeneration=i + 3))
            history.append(dict(index=i, name=name, owner=frame_owner(f), frameGeneration=i + 3, text=text,
                                label=label, pixels=pixel, inputY=13.5, headerY=98, rowY=126, firstRowId='main-row', height=500, keptHeight=500))
            if pixel:
                captured.append(name);steps.append(dict(step={'name': name, 'append':'x'}, index=i,runtime=ri,frame=f,inputValue=text,
                    footerSemantics=['footer-action:run='+label],input={'y':13.5},firstHeader={'y':98},firstRow={'y':126,'semanticId':'main-row'},windowHeight=500))
        runs.append(dict(runtime=ri, cleanupClosed=True, replayedSteps=0 if ri == 0 else 2, capturedSteps=captured, history=history))
    return steps, runs


class WindowHistoryTests(unittest.TestCase):
    def test_stitched_wait_ask_wait_is_not_one_users_experience(self):
        steps, runs = fixture()
        h = validated_histories(steps,runs)
        self.assertFalse(reversals(h));self.assertEqual(stress.grade(h,steps), ([],[],[0,0]))

    def test_real_return_to_an_earlier_caption_fails_across_the_image_boundary(self):
        steps, runs = fixture();runs[1]['history'][0]['label']='Wait'
        h=validated_histories(steps,runs)
        self.assertEqual(reversals(h), [(2,'window 2, w2: ↵ returned to “Wait”')]);self.assertTrue(stress.grade(h,steps)[0])

    def test_replayed_geometry_is_measured_even_when_all_screenshots_match(self):
        steps,runs=fixture();runs[1]['history'][1]['inputY']+=4
        failures,_,scores=stress.grade(validated_histories(steps,runs),steps)
        self.assertTrue(any('input moved' in f for f in failures));self.assertEqual(scores[1],8/500)

    def test_chat_action_below_a_reply_must_join_both_painted_edges(self):
        s=dict(view='chat',variant='ScriptList',firstRowId='chat-next:chat:copy',rowY=347,headerY=98,headerHeight=28,
               beforeFirstRow=[{'id':'chat-history','y':126,'h':193},{'id':'oneWindowSectionHeader:1','y':319,'h':28}])
        self.assertEqual(content_anchor(s),126)
        for change in (lambda x:x.update(rowY=353),lambda x:x['beforeFirstRow'][0].update(y=132),lambda x:x['beforeFirstRow'].pop()):
            altered=copy.deepcopy(s);change(altered)
            with self.assertRaises(ValueError):content_anchor(altered)
        self.assertEqual(content_anchor(dict(s,firstRowId='main-list-row:other')),347)

    def test_missing_prefix_wrong_lifetime_and_mismatched_visual_witness_fail_closed(self):
        steps,runs=fixture()
        for change in (lambda h:h.pop(0),lambda h:h[0].update(owner=runs[0]['history'][0]['owner']),
                       lambda h:h[1].update(frameGeneration=h[0]['frameGeneration']),lambda h:h[-1].update(label='unwitnessed')):
            modified=copy.deepcopy(runs);change(modified[1]['history'])
            with self.assertRaises(ValueError): validated_histories(steps,modified)


if __name__ == '__main__': unittest.main()
