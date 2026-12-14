M: MODULE
  DCL waited INT INIT := 0;
  DCL expired_flag INT INIT := 0;
  DCL not_expired INT INIT := 0;

  Waiter: PROCESS ();
    AFTER MILLISECS(5) IN
      WAIT();
    TIMEOUT
      waited := 1;
    END;
    ASSERT waited = 1;
  END Waiter;

  Expired: PROCESS ();
    AFTER MILLISECS(0) IN
      EXPIRED();
      expired_flag := 99;
    TIMEOUT
      expired_flag := 1;
    END;
    ASSERT expired_flag = 1;
  END Expired;

  NotExpired: PROCESS ();
    AFTER SECS(1) IN
      EXPIRED();
      not_expired := 1;
    TIMEOUT
      not_expired := 99;
    END;
    ASSERT not_expired = 1;
  END NotExpired;

  START Waiter();
  START Expired();
  START NotExpired();
END M;
