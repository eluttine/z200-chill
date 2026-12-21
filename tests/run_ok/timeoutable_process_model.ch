M: MODULE
  DCL outer_got INT INIT := 0;
  DCL inner_got INT INIT := 0;
  DCL nested_inner_got INT INIT := 0;
  DCL delay_body_got INT INIT := 0;
  DCL delay_wait_got INT INIT := 0;
  DCL delay_expired_got INT INIT := 0;
  DCL cooperative_flag INT INIT := 0;

  OuterFirst: PROCESS ();
    AFTER MILLISECS(20) IN
      AFTER SECS(1) IN
        WAIT();
      TIMEOUT
        nested_inner_got := 99;
      END;
    TIMEOUT
      outer_got := 1;
    END;
    ASSERT outer_got = 1 AND nested_inner_got = 0;
  END OuterFirst;

  InnerFirst: PROCESS ();
    AFTER SECS(1) IN
      AFTER MILLISECS(5) IN
        WAIT();
      TIMEOUT
        inner_got := 1;
      END;
      ASSERT inner_got = 1;
    TIMEOUT
      outer_got := 2;
    END;
  END InnerFirst;

  DelayNoBlock: PROCESS ();
    AFTER MILLISECS(0) DELAY IN
      ASSERT TRUE;
    TIMEOUT
      delay_body_got := 99;
    END;
    ASSERT delay_body_got = 0;
  END DelayNoBlock;

  DelayWait: PROCESS ();
    DCL never EVENT;
    AFTER MILLISECS(0) DELAY IN
      DELAY never;
    TIMEOUT
      delay_wait_got := 1;
    END;
    ASSERT delay_wait_got = 1;
  END DelayWait;

  DelayExpired: PROCESS ();
    AFTER MILLISECS(0) DELAY IN
      EXPIRED();
    TIMEOUT
      delay_expired_got := 1;
    END;
    ASSERT delay_expired_got = 1;
  END DelayExpired;

  Waiter: PROCESS ();
    AFTER MILLISECS(10) IN
      WAIT();
    TIMEOUT
      ASSERT cooperative_flag = 1;
    END;
  END Waiter;

  Waker: PROCESS ();
    AFTER MILLISECS(2) DELAY IN
      WAIT();
    TIMEOUT
      cooperative_flag := 1;
    END;
  END Waker;

  START OuterFirst();
  START InnerFirst();
  START DelayNoBlock();
  START DelayWait();
  START DelayExpired();
  START Waiter();
  START Waker();
END M;
